#!/usr/bin/env bash
# Generate a signed repository on a clean staging tree, independently of AUR.
set -euo pipefail
pkg=$(realpath "$1")
name=$(basename "$pkg")
[[ $name =~ ^kotozumi-[0-9]+\.[0-9]+\.[0-9]+-1-x86_64\.pkg\.tar\.zst$ ]]
scripts=$(dirname "$(realpath "$0")")
mkdir -p "$2/arch/x86_64"
cd "$2"
source "$scripts/repo-signing.sh"
cd arch/x86_64
install -m644 "$pkg" "$name"
sign --output "$name.sig" --detach-sign "$name"
gpgv --keyring "$PWD/../../kotozumi.gpg" "$name.sig" "$name"
if command -v repo-add >/dev/null; then
    repo-add kotozumi.db.tar.gz "$name"
else
    # The container only sees public package bytes and the detached signature.
    docker run --rm -v "$PWD:/repo" -w /repo archlinux:base bash -euc '
        repo-add kotozumi.db.tar.gz "$1"
        chown --reference="$1" kotozumi.*
    ' bash "$name"
fi
for kind in db files; do
    # Materialize aliases so Pages never needs to serve symlinks.
    base="kotozumi.$kind"
    rm -f "$base"
    cp "$base.tar.gz" "$base"
    sign --output "$base.sig" --detach-sign "$base"
    gpgv --keyring "$PWD/../../kotozumi.gpg" "$base.sig" "$base"
    cp "$base.sig" "$base.tar.gz.sig"
done
tar -xOzf kotozumi.db --wildcards '*/desc' | grep -Fx "$name"
