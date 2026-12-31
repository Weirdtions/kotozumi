#!/usr/bin/env bash
# Keep signed indexes and checksums on gh-pages. Pages Actions serves the
# complete tree, including packages too large to store as individual Git blobs.
set -euo pipefail
incoming=$(realpath "$1")
cd "$2"
touch .nojekyll
for channel in apt pacman; do
    if [[ $channel == apt ]]; then folder=pool/main; else folder=arch/x86_64; fi
    meta="$channel.sha256"
    if [[ -f $incoming/$channel/$meta ]]; then
        if [[ -f $meta ]]; then
            previous=$(cut -d' ' -f3 "$meta" | grep -oE '[0-9]+\.[0-9]+\.[0-9]+')
            next=$(cut -d' ' -f3 "$incoming/$channel/$meta" | grep -oE '[0-9]+\.[0-9]+\.[0-9]+')
            [[ $(printf '%s\n' "$previous" "$next" | sort -V | tail -1) == "$next" ]] || {
                echo "Refusing $channel downgrade from $previous to $next" >&2; exit 1;
            }
        fi
        if [[ $channel == apt ]]; then rm -rf dists/stable pool/main; else rm -rf arch/x86_64; fi
        cp -a "$incoming/$channel/." .
    elif [[ -f $meta ]]; then
        # A channel failed this run. Rehydrate its last good package.
        path=$(cut -d' ' -f3 "$meta")
        [[ $path == "$folder/"* && $path != *..* ]]
        name=$(basename "$path")
        [[ $name =~ ^(Kotozumi_|kotozumi-)([0-9]+\.[0-9]+\.[0-9]+)(_amd64\.deb|-1-x86_64\.pkg\.tar\.zst)$ ]]
        mkdir -p "$folder"
        gh release download "v${BASH_REMATCH[2]}" --repo "$GITHUB_REPOSITORY" --pattern "$name" --dir "$folder"
    fi
    if [[ -f $meta ]]; then sha256sum --check "$meta"; fi
done
if [[ ! -f index.html ]]; then
    echo '<a href="https://github.com/Weirdtions/kotozumi#installation">Kotozumi installation</a>' > index.html
fi
if [[ -f arch/x86_64/kotozumi.db ]]; then
    gpgv --keyring "$PWD/kotozumi.gpg" arch/x86_64/kotozumi.db.sig arch/x86_64/kotozumi.db
fi
if [[ -f dists/stable/InRelease ]]; then
    gpgv --keyring "$PWD/kotozumi.gpg" dists/stable/InRelease
fi
