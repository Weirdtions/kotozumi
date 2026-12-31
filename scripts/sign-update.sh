#!/usr/bin/env bash
# Sign the exact bytes from the draft, then sign the complete cross-platform manifest.
set -euo pipefail
version=$1
dir=$(realpath "$2")
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
: "${TAURI_UPDATER_PUBLIC_KEY:?Missing updater public key}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
printf %s "$TAURI_UPDATER_PUBLIC_KEY" | base64 -d > "$tmp/key.pub"
sign() {
    local file=$1
    test -s "$file"
    pnpm tauri signer sign --app-version "$version" "$file" >/dev/null
    base64 -d "$file.sig" > "$tmp/check.sig"
    minisign -Vm "$file" -p "$tmp/key.pub" -x "$tmp/check.sig"
    grep -Fq $'\tversion:'"$version" "$tmp/check.sig"
}
linux="Kotozumi_${version}_amd64.AppImage"
nsis="Kotozumi_${version}_x64-setup.exe"
msi="Kotozumi_${version}_x64_en-US.msi"
for name in "$linux" "$nsis" "$msi"; do sign "$dir/$name"; done
base="https://github.com/$GITHUB_REPOSITORY/releases/download/v$version"
jq -n --arg version "$version" --arg date "$(date -u +%FT%TZ)" \
    --arg linux "$base/$linux" --arg nsis "$base/$nsis" --arg msi "$base/$msi" \
    --arg ls "$(cat "$dir/$linux.sig")" --arg ns "$(cat "$dir/$nsis.sig")" --arg ms "$(cat "$dir/$msi.sig")" \
    '{version:$version, pub_date:$date, platforms:{
      "linux-x86_64":{url:$linux,signature:$ls},
      "windows-x86_64":{url:$nsis,signature:$ns},
      "windows-x86_64-nsis":{url:$nsis,signature:$ns},
      "windows-x86_64-msi":{url:$msi,signature:$ms}
    }}' > "$dir/latest.json"
sign "$dir/latest.json"
