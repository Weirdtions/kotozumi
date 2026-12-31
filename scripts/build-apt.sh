#!/usr/bin/env bash
# Build the public tree in a separate checkout. No private key enters this tree.
set -euo pipefail
deb=$(realpath "$1")
scripts=$(dirname "$(realpath "$0")")
cd "$2"
source "$scripts/repo-signing.sh"
touch .nojekyll
dist=dists/stable
index=$dist/main/binary-amd64
mkdir -p pool/main "$index"
install -m644 "$deb" pool/main/
dpkg-scanpackages --arch amd64 --multiversion pool/main /dev/null > "$index/Packages"
grep -qx 'Package: kotozumi' "$index/Packages"
gzip -9nc "$index/Packages" > "$index/Packages.gz"
rm -f "$dist"/{InRelease,Release,Release.gpg}
apt-ftparchive -o APT::FTPArchive::Release::Origin=Kotozumi \
    -o APT::FTPArchive::Release::Label=Kotozumi \
    -o APT::FTPArchive::Release::Suite=stable \
    -o APT::FTPArchive::Release::Codename=stable \
    -o APT::FTPArchive::Release::Architectures=amd64 \
    -o APT::FTPArchive::Release::Components=main \
    release "$dist" > "$GNUPGHOME/Release"
install -m644 "$GNUPGHOME/Release" "$dist/Release"
sign --output "$dist/InRelease" --clearsign "$dist/Release"
sign --output "$dist/Release.gpg" -abs "$dist/Release"
gpgv --keyring "$PWD/kotozumi.gpg" "$dist/InRelease"
gpgv --keyring "$PWD/kotozumi.gpg" "$dist/Release.gpg" "$dist/Release"
cat > index.html <<HTML
<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Kotozumi · APT</title>
<h1>Kotozumi 言積み</h1><p>Ubuntu &amp; Debian · amd64 · public key <code>$fingerprint</code></p>
<pre>curl -fsSL https://weirdtions.github.io/kotozumi/kotozumi.gpg | sudo tee /usr/share/keyrings/kotozumi.gpg &gt;/dev/null
echo 'deb [arch=amd64 signed-by=/usr/share/keyrings/kotozumi.gpg] https://weirdtions.github.io/kotozumi stable main' | sudo tee /etc/apt/sources.list.d/kotozumi.list &gt;/dev/null
sudo apt update &amp;&amp; sudo apt install kotozumi</pre>
<p><a href="https://github.com/Weirdtions/kotozumi#arch-linux--cachyos">Arch Linux and CachyOS installation</a></p>
<a href="https://github.com/Weirdtions/kotozumi">Project &amp; documentation</a></html>
HTML
