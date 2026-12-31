#!/usr/bin/env bash
# Resolve one published, stable GitHub release. Never consume a draft or a CI artifact.
set -euo pipefail
args=()
if [[ -n ${TAG:-} ]]; then
    [[ $TAG =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 2
    args+=("$TAG")
fi
release=$(gh release view "${args[@]}" --repo "$GITHUB_REPOSITORY" --json tagName,isDraft,isPrerelease,assets)
tag=$(jq -er 'select(.isDraft == false and .isPrerelease == false) | .tagName' <<< "$release")
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 2
version=${tag#v}
echo "tag=$tag" >> "$GITHUB_OUTPUT"
echo "version=$version" >> "$GITHUB_OUTPUT"

if [[ $1 == winget ]]; then
    jq -e --arg name "Kotozumi_${version}_x64-setup.exe" \
        'any(.assets[]; .name == $name and .size > 0)' <<< "$release"
    exit 0
fi
name="Kotozumi_${version}_amd64.deb"
if [[ $1 == pacman ]]; then
    name="kotozumi-$version-1-x86_64.pkg.tar.zst"
fi
dir=$(mktemp -d)
gh release download "$tag" --repo "$GITHUB_REPOSITORY" --pattern "$name" --dir "$dir"
deb="$dir/$name"
if [[ $1 != pacman ]]; then
    [[ $(dpkg-deb -f "$deb" Package) == kotozumi ]]
    [[ $(dpkg-deb -f "$deb" Architecture) == amd64 ]]
    [[ $(dpkg-deb -f "$deb" Version) == "$version" ]]
fi
hash=$(sha256sum "$deb" | cut -d' ' -f1)
digest=$(jq -r --arg name "$name" '.assets[] | select(.name == $name) | .digest // empty' <<< "$release")
[[ -z $digest || $digest == "sha256:$hash" ]]
echo "asset=$deb" >> "$GITHUB_OUTPUT"
echo "deb=$deb" >> "$GITHUB_OUTPUT"
echo "sha256=$hash" >> "$GITHUB_OUTPUT"
