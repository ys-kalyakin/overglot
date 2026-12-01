#!/bin/sh
# Install the latest Overglot release into ~/.local without root.
#
#   wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | sh
#
# Optional environment variables:
#   PREFIX   installation prefix (default: ~/.local)
#   VERSION  release to install, for example 0.1.0 (default: latest)
set -eu

REPO=ys-kalyakin/overglot
PREFIX=${PREFIX:-"$HOME/.local"}
VERSION=${VERSION:-}

die() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

fetch() {
    if command -v wget >/dev/null 2>&1; then
        wget -q -O "$2" "$1"
    elif command -v curl >/dev/null 2>&1; then
        curl -fsSL -o "$2" "$1"
    else
        die "wget or curl is required"
    fi
}

[ "$(uname -s)" = "Linux" ] || die "Overglot supports Linux only"
[ "$(uname -m)" = "x86_64" ] || die "Overglot supports x86_64 only"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

if [ -z "$VERSION" ]; then
    fetch "https://api.github.com/repos/$REPO/releases/latest" "$tmp/release.json" ||
        die "could not query the latest release; set VERSION to install a specific one"
    VERSION=$(sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"v\{0,1\}\([^"]*\)".*/\1/p' \
        "$tmp/release.json" | head -n 1)
    [ -n "$VERSION" ] || die "could not read the latest version; set VERSION to install a specific one"
fi
VERSION=${VERSION#v}

archive="overglot-$VERSION-x86_64-unknown-linux-gnu.tar.gz"
base="https://github.com/$REPO/releases/download/v$VERSION"

fetch "$base/$archive" "$tmp/$archive" || die "download failed: $base/$archive"
fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS" || die "download failed: $base/SHA256SUMS"

command -v sha256sum >/dev/null 2>&1 || die "sha256sum is required"
(cd "$tmp" && sha256sum --check --ignore-missing SHA256SUMS >/dev/null) ||
    die "checksum verification failed"

mkdir -p "$PREFIX"
tar -xzf "$tmp/$archive" -C "$PREFIX"

# Refresh desktop caches so the new entry and icon appear immediately.
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
fi
if [ -f "$PREFIX/share/icons/hicolor/index.theme" ] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t -q "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
fi

cat <<MSG
Installed Overglot $VERSION to $PREFIX

  binary:  $PREFIX/bin/overglot
  desktop: $PREFIX/share/applications/overglot.desktop
  docs:    $PREFIX/share/doc/overglot

Run it with:

  overglot

If the command is not found, add $PREFIX/bin to PATH.
MSG
