# Sourced by the Pages index builders. Keep keys outside the published tree.
export GNUPGHOME
GNUPGHOME=$(mktemp -d)
trap 'gpgconf --kill gpg-agent || true; rm -rf "$GNUPGHOME"' EXIT
printf '%s\n' "$GPG_PRIVATE_KEY" | gpg --batch --import
unset GPG_PRIVATE_KEY
fingerprint=$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1=="fpr" && !found {print $10; found=1}')
test -n "$fingerprint"
gpg --batch --export "$fingerprint" > kotozumi.gpg
test -s kotozumi.gpg
sign() {
    printf '%s\n' "${GPG_PASSPHRASE:-}" | gpg --batch --yes --pinentry-mode loopback \
        --passphrase-fd 0 --local-user "$fingerprint" --digest-algo SHA256 "$@"
}
