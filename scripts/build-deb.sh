#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
arch="$(dpkg --print-architecture)"
name="directory-saver_${version}_${arch}"

cargo build --release --locked

# dpkg-shlibdeps only runs inside a source tree and expects the binary under
# debian/<package>/, so stage the package there.
tree="$(mktemp -d)"
trap 'rm -rf "$tree"' EXIT
stage="$tree/debian/directory-saver"
mkdir -p "$stage/DEBIAN"
install -Dm755 target/release/directory-saver "$stage/usr/bin/directory-saver"
install -Dm644 packaging/directory-saver.desktop "$stage/usr/share/applications/directory-saver.desktop"
mkdir -p "$stage/usr/share/icons"
cp -r assets/icons/hicolor "$stage/usr/share/icons/hicolor"
find "$stage/usr/share/icons" -type d -exec chmod 755 {} + -o -type f -exec chmod 644 {} +

printf 'Source: directory-saver\n\nPackage: directory-saver\nArchitecture: any\n' >"$tree/debian/control"
linked="$(cd "$tree" && dpkg-shlibdeps -O debian/directory-saver/usr/bin/directory-saver)"
linked="${linked#shlibs:Depends=}"

# gpui dlopens these at runtime, so dpkg-shlibdeps can't see them.
depends="$linked, libvulkan1, libwayland-client0"

cat >"$stage/DEBIAN/control" <<EOF
Package: directory-saver
Version: $version
Architecture: $arch
Maintainer: Directory Saver <noreply@localhost>
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Depends: $depends
Recommends: mesa-vulkan-drivers | vulkan-icd
Section: utils
Priority: optional
Homepage: https://github.com/danirisdiandita/Directory-Saver
Description: Bookmark directories and jump back to them
 A small, keyboard-driven desktop app for saving the directories you use
 often and opening them in your file manager or a terminal.
EOF

mkdir -p dist
dpkg-deb --build --root-owner-group "$stage" "dist/$name.deb" >/dev/null
echo "dist/$name.deb"
