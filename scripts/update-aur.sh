#!/usr/bin/env bash
set -euo pipefail
if [[ $# != 2 || ! $1 =~ ^[0-9]+\.[0-9]+\.[0-9]+$ || ! $2 =~ ^[[:xdigit:]]{64}$ || $2 =~ ^0+$ ]]; then
    echo "Usage: $0 VERSION SHA256 (without leading 'v')" >&2
    exit 2
fi
cd "$(dirname "$0")/../packaging/aur/kotozumi-bin"
version=$1
hash=${2,,}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -E "s/^pkgver=.*/pkgver=$version/;s/^sha256sums=.*/sha256sums=('$hash')/" PKGBUILD >"$tmp/PKGBUILD"
if command -v makepkg >/dev/null && (( EUID != 0 )); then
    (cd "$tmp" && makepkg --printsrcinfo) >"$tmp/.SRCINFO"
else
    # Ubuntu CI uses the checked-in makepkg output as its template.
    sed -E "s/^([[:space:]]+pkgver = ).*/\1$version/;s/^([[:space:]]+sha256sums = ).*/\1$hash/;s@/download/v[^/]+/@/download/v$version/@;s/Kotozumi_[0-9.]+_amd64.deb/Kotozumi_${version}_amd64.deb/g" .SRCINFO >"$tmp/.SRCINFO"
fi
grep -Fq "pkgver = $version" "$tmp/.SRCINFO"
grep -Fq "sha256sums = $hash" "$tmp/.SRCINFO"
grep -Fq "/download/v$version/Kotozumi_${version}_amd64.deb" "$tmp/.SRCINFO"
install -m644 "$tmp/PKGBUILD" PKGBUILD
install -m644 "$tmp/.SRCINFO" .SRCINFO
