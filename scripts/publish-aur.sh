#!/usr/bin/env bash
set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 077
printf '%s\n' "$AUR_SSH_PRIVATE_KEY" > "$work/key"
unset AUR_SSH_PRIVATE_KEY
# Compare with the Ed25519 fingerprint published at https://aur.archlinux.org/.
ssh-keyscan -T 15 -t ed25519 aur.archlinux.org > "$work/hosts"
[[ $(ssh-keygen -lf "$work/hosts" | awk '{print $2}') == 'SHA256:RFzBCUItH9LZS0cKB5UE6ceAYhBD5C8GeOBip8Z11+4' ]]
export GIT_SSH_COMMAND="ssh -i $work/key -o BatchMode=yes -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile=$work/hosts"
git clone ssh://aur@aur.archlinux.org/kotozumi-bin.git "$work/aur"
install -m644 packaging/aur/kotozumi-bin/{PKGBUILD,.SRCINFO} "$work/aur/"
cd "$work/aur"
git add PKGBUILD .SRCINFO
if ! git diff --cached --quiet; then
    git -c user.name=Weirdtions -c user.email=Weirdtions@users.noreply.github.com commit -m "kotozumi-bin $1"
    git push origin HEAD:master
fi
