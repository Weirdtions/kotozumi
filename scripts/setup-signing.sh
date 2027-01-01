#!/usr/bin/env bash
# Check release credentials locally. Only --upload may write repository settings.
set +x
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
repo=Weirdtions/kotozumi
key="$HOME/.tauri/kotozumi.key"
mode=${1:---check}
[[ $# -le 1 && ( $mode == --check || $mode == --upload ) ]] || {
    echo "Usage: $0 [--check|--upload]" >&2; exit 2
}
for bin in pnpm gpg gpgv minisign jq; do
    command -v "$bin" >/dev/null || { echo "Missing $bin" >&2; exit 1; }
done
if [[ $mode == --upload ]]; then
    gh auth status --hostname github.com
    existing=$(gh secret list -R "$repo" --json name --jq '.[].name')
    variables=$(gh variable list -R "$repo" --json name --jq '.[].name')
    echo "Existing signing settings in $repo:"
    printf '%s\n' "$existing" "$variables" | grep -E '^(TAURI_|GPG_)' || true
    if grep -qx TAURI_UPDATER_PUBLIC_KEY <<<"$variables"; then
        current=$(gh variable get TAURI_UPDATER_PUBLIC_KEY -R "$repo")
        if [[ ! -s $key.pub || $(<"$key.pub") != "$current" ]]; then
            echo "Restore the original Tauri key pair. The public key on GitHub differs." >&2
            exit 1
        fi
    elif grep -qx TAURI_SIGNING_PRIVATE_KEY <<<"$existing" && [[ ! -s $key ]]; then
        echo "Restore the existing Tauri key before continuing." >&2
        exit 1
    fi
fi
if [[ ! -e $key && ! -e $key.pub ]]; then
    echo "If a release key already exists, restore it instead. Use a password for new keys."
    read -rp "Type GENERATE to create a new Tauri key pair: " answer
    [[ $answer == GENERATE ]] || exit 1
    mkdir -p "$HOME/.tauri"
    node_modules/.bin/tauri signer generate -w "$key"
fi
[[ -s $key && -s $key.pub ]] || { echo "Incomplete Tauri key pair." >&2; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
version=$(python3 scripts/check-version.py)
for suffix in amd64.AppImage x64-setup.exe x64_en-US.msi; do
    printf 'Signature check for %s\n' "$suffix" > "$tmp/Kotozumi_${version}_$suffix"
done
read -rsp "Tauri key password: " password; echo
GITHUB_REPOSITORY="$repo" TAURI_UPDATER_PUBLIC_KEY="$(<"$key.pub")" \
    TAURI_SIGNING_PRIVATE_KEY="$(<"$key")" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$password" \
    scripts/sign-update.sh "$version" "$tmp"
gpg --list-secret-keys --keyid-format long kotozumi
read -rp "Full Kotozumi GPG primary fingerprint (no spaces): " fingerprint
fingerprint=${fingerprint^^}
[[ $fingerprint =~ ^[A-F0-9]{40}$ ]] || exit 1
gpg --with-colons --list-secret-keys kotozumi | awk -F: '$1=="sec"{primary=1} $1=="fpr" && primary{print $10;primary=0}' | grep -Fx "$fingerprint"
read -rsp "GPG passphrase: " passphrase; echo
private=$(printf '%s\n' "$passphrase" | gpg --batch --pinentry-mode loopback --passphrase-fd 0 \
    --armor --export-secret-keys "$fingerprint")
[[ -n $private ]] || exit 1
(
    scripts="$PWD/scripts"
    cd "$tmp"
    GPG_PRIVATE_KEY=$private
    GPG_PASSPHRASE=$passphrase
    source "$scripts/repo-signing.sh"
    sign --output test.sig --detach-sign latest.json
    gpgv --keyring "$tmp/kotozumi.gpg" test.sig latest.json
)
echo "Local signature checks passed for $version."
[[ $mode == --upload ]] || exit 0
if [[ -z $password || -z $passphrase ]]; then
    echo "Use password-protected signing keys for automated setup." >&2
    exit 1
fi
echo "This writes five signing settings in $repo and replaces existing values."
read -rp "Confirm the GPG fingerprint and key backups. Type UPLOAD to proceed: " answer
[[ $answer == UPLOAD ]] || exit 1
gh variable set TAURI_UPDATER_PUBLIC_KEY -R "$repo" < "$key.pub"
gh secret set TAURI_SIGNING_PRIVATE_KEY -R "$repo" < "$key"
printf %s "$password" | gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD -R "$repo"
printf '%s\n' "$private" | gh secret set GPG_PRIVATE_KEY -R "$repo"
printf %s "$passphrase" | gh secret set GPG_PASSPHRASE -R "$repo"
echo "Signing configuration uploaded. No release or tag was created."
