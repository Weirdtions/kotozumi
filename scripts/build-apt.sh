#!/usr/bin/env bash
# Build the public tree in a separate checkout. No private key enters this tree.
set -euo pipefail
deb=$(realpath "$1")
cd "$2"
export GNUPGHOME
GNUPGHOME=$(mktemp -d)
trap 'gpgconf --kill gpg-agent || true; rm -rf "$GNUPGHOME"' EXIT
printf '%s\n' "$GPG_PRIVATE_KEY" | gpg --batch --import
unset GPG_PRIVATE_KEY
fingerprint=$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1=="fpr" && !found {print $10; found=1}')
test -n "$fingerprint"
gpg --batch --export "$fingerprint" > kotozumi.gpg
test -s kotozumi.gpg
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
sign() {
    printf '%s\n' "${GPG_PASSPHRASE:-}" | gpg --batch --yes --pinentry-mode loopback \
        --passphrase-fd 0 --local-user "$fingerprint" --digest-algo SHA256 "$@"
}
sign --output "$dist/InRelease" --clearsign "$dist/Release"
sign --output "$dist/Release.gpg" -abs "$dist/Release"
gpgv --keyring "$PWD/kotozumi.gpg" "$dist/InRelease"
gpgv --keyring "$PWD/kotozumi.gpg" "$dist/Release.gpg" "$dist/Release"
cat > index.html <<HTML
<!doctype html><html lang="es"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Kotozumi · APT</title>
<h1>Kotozumi 言積み</h1><p>Ubuntu y Debian · amd64 · clave pública <code>$fingerprint</code></p>
<pre>curl -fsSL https://weirdtions.github.io/kotozumi/kotozumi.gpg -o /tmp/kotozumi.gpg
sudo install -Dm644 /tmp/kotozumi.gpg /usr/share/keyrings/kotozumi.gpg
echo 'deb [arch=amd64 signed-by=/usr/share/keyrings/kotozumi.gpg] https://weirdtions.github.io/kotozumi stable main' | sudo tee /etc/apt/sources.list.d/kotozumi.list
sudo apt update &amp;&amp; sudo apt install kotozumi</pre>
<a href="https://github.com/Weirdtions/kotozumi">Proyecto y documentación</a></html>
HTML
