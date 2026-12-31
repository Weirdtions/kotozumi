#!/usr/bin/env bash
# Run unprivileged in an Arch environment. Reuse the AUR binary recipe,
# but give the official package its own name and conflict declaration.
set -euo pipefail
deb=$(realpath "$1")
version=$2
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ $(basename "$deb") == "Kotozumi_${version}_amd64.deb" ]]
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
hash=$(sha256sum "$deb" | cut -d' ' -f1)
sed -E "s/^pkgname=.*/pkgname=kotozumi/;s/^pkgver=.*/pkgver=$version/;s/^sha256sums=.*/sha256sums=('$hash')/; /^provides=/d; s/^conflicts=.*/conflicts=('kotozumi-bin')/" \
    "$(dirname "$0")/../packaging/aur/kotozumi-bin/PKGBUILD" > "$work/PKGBUILD"
cp "$deb" "$work/"
cd "$work"
PKGEXT=.pkg.tar.zst makepkg --nodeps --clean --noconfirm
pkg="kotozumi-$version-1-x86_64.pkg.tar.zst"
bsdtar -xOf "$pkg" .PKGINFO | grep -Fx "pkgname = kotozumi"
bsdtar -tf "$pkg" | grep -Fx usr/bin/kotozumi
cp "$pkg" "$(dirname "$deb")/"
