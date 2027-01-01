# Release & Distribution Runbook — Kotozumi (言積み)

This guide covers one-time distribution channel setup and the repeatable release workflow for **Kotozumi** (`Weirdtions/kotozumi`).

---

## Two-Stage Release Architecture

To prevent broken or half-published releases, building and channel publishing are split into two workflows:

1. **Stage 1 — `.github/workflows/release.yml`** (triggered by pushing a `v*` tag or manually via `workflow_dispatch`):
   - Verifies that the version matches across `package.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`, and `packaging/arch/PKGBUILD` (`scripts/check-version.py`).
   - Builds **Windows x64** (`nsis`, `msi`) and **Linux amd64** (`appimage`, `deb`) in parallel using `tauri-apps/tauri-action@v1`.
   - Uploads all 4 installers to a single **Draft Release** and verifies them in the `verify` job:
     - `Kotozumi_<ver>_amd64.deb`
     - `Kotozumi_<ver>_amd64.AppImage`
     - `Kotozumi_<ver>_x64-setup.exe`
     - `Kotozumi_<ver>_x64_en-US.msi`
   - Builds the official `kotozumi-<ver>-1-x86_64.pkg.tar.zst` from the verified Debian package. Signs AppImage, NSIS and MSI with the release version and signs the combined `latest.json` separately. The draft must contain all four detached `.sig` files.
2. **Stage 2 — `.github/workflows/publish-channels.yml`** (triggered automatically when clicking **Publish release** on GitHub, or manually via `workflow_dispatch`):
   - Runs **`publish-apt-repo`**, **`publish-pacman`**, **`publish-aur`**, and **`publish-winget`**.
   - Each job checks whether its required secret is configured; if missing, it writes a clean notice to the Job Summary and skips without blocking the other channels.

---

## One-Time Channel Setup

### Interactive signing setup on Arch / CachyOS

From the repository root, use a trusted checkout and an interactive terminal. The helper targets `Weirdtions/kotozumi`. You need repository administration access and an existing password-protected GPG signing key with Kotozumi in its user ID. See section 1 below if you need a new key. Check the full primary fingerprint against the previously published key before uploading. Avoid rotating keys during an upgrade.

```bash
sudo pacman -Syu --needed github-cli minisign gnupg jq
gh auth login --hostname github.com --web
pnpm install --frozen-lockfile
scripts/setup-signing.sh --upload
```

The helper lists existing signing setting names, checks the Tauri public key if configured and offers to generate a missing key pair. Choose a strong password and back up both files outside the checkout before confirming upload. It tests the release signing script on sample files, imports the selected GPG key in a temporary keyring and verifies a detached signature. Only type `UPLOAD` after checking the repository and selected keys. Uploads replace the four signing secrets and the Tauri public variable individually. If interrupted, rerun with the same keys. No tag is created. Use `scripts/setup-signing.sh --check` for local checks without GitHub access.

### Required Tauri updater key

Generate the key once outside the checkout. Keep an encrypted offline backup of the private key and password. Losing them prevents updates to existing installations.

```bash
umask 077
mkdir -p "$HOME/.tauri"
pnpm tauri signer generate -w "$HOME/.tauri/kotozumi.key"
```

Under **Settings → Secrets and variables → Actions**, set the repository **variable** `TAURI_UPDATER_PUBLIC_KEY` to the full contents of `kotozumi.key.pub`. Add the two Tauri secrets listed below. Use the original file contents without additional encoding. Never put the private key in a variable or in the repository.

The first signed release needs a manual install. For later versions, check **Settings → Updates** on an older signed install. The client verifies `latest.json.sig` before using the manifest, then verifies the selected installer and version. Keep the same key across releases. Local builds omit the key and disable in-app updates.

### 1. APT and pacman on GitHub Pages

#### A. Generate a GPG signing key

```bash
gpg --full-generate-key
```

Recommended settings: **ECC (sign and encrypt)** or **RSA 4096**, no expiration (or a scheduled renewal reminder), real name `Kotozumi Release Signing`, and a strong passphrase.

For manual setup, replace `FULL_FINGERPRINT` with the primary fingerprint to send the armored key directly to GitHub. Skip this if you used the helper.

```bash
gpg --list-secret-keys --keyid-format=long
gpg --armor --export-secret-keys FULL_FINGERPRINT | gh secret set GPG_PRIVATE_KEY -R Weirdtions/kotozumi
```

#### B. Add GitHub Actions secrets

Under **Settings → Secrets and variables → Actions** in `Weirdtions/kotozumi`, add:

| Secret | Value |
|---|---|
| `GPG_PRIVATE_KEY` | Full `-----BEGIN PGP PRIVATE KEY BLOCK----- ... -----END PGP PRIVATE KEY BLOCK-----` block |
| `GPG_PASSPHRASE` | GPG key passphrase (optional if the key has no passphrase) |

#### C. Enable GitHub Pages

1. Set **Settings → Pages → Source → GitHub Actions** before publishing. Allow the `github-pages` environment to deploy release tags and the default branch for manual runs.
2. Publish the GPG fingerprint through a trusted independent channel for users to verify before locally signing the key.
3. After publication, APT signs its Release indexes and pacman signs the package and both indexes generated by `repo-add`. The shared Pages job commits metadata and checksums to `gh-pages`, then deploys the full site through Actions. Large binaries stay in Releases and the Pages deployment artifact. If one channel fails, the job restores its previous package using the stored checksum.
4. Verify `https://weirdtions.github.io/kotozumi/kotozumi.gpg`, `dists/stable/InRelease` and `arch/x86_64/kotozumi.db.sig` under the same site. Follow the pacman setup below on a clean Arch system to test `sudo pacman -S kotozumi`. Keep previous release assets available for recovery.

---

#### D. Test a new pacman deployment

After the first signed Pages deployment, download the public key and compare its full fingerprint with the maintainer's independently published fingerprint. Stop if it is missing or differs.

```bash
curl -fsSL https://weirdtions.github.io/kotozumi/kotozumi.gpg -o kotozumi.gpg
gpg --show-keys --fingerprint kotozumi.gpg
```

After verification, replace `FULL_FINGERPRINT` with that fingerprint, without spaces.

```bash
sudo pacman-key --add kotozumi.gpg
sudo pacman-key --lsign-key FULL_FINGERPRINT
```

Append this block once to `/etc/pacman.conf`, keeping `$arch` literal.

```ini
[kotozumi]
SigLevel = Required
Server = https://weirdtions.github.io/kotozumi/arch/$arch
```

```bash
sudo pacman -Syu
sudo pacman -S kotozumi
```

Only advertise this channel in the README after verifying installation. Include the full fingerprint and the one-time repository setup instructions.

### 2. AUR Binary Package (`paru -S kotozumi-bin`)

#### A. Generate a dedicated SSH key for the AUR

```bash
ssh-keygen -t ed25519 -C "kotozumi-aur-ci" -f ~/.ssh/kotozumi_aur -N ""
cat ~/.ssh/kotozumi_aur.pub
```

1. Sign in to [aur.archlinux.org](https://aur.archlinux.org/) → **My Account** and paste the public key (`kotozumi_aur.pub`) under *SSH Public Key*.
2. Under **Settings → Secrets and variables → Actions** on GitHub, add:

| Secret | Value |
|---|---|
| `AUR_SSH_PRIVATE_KEY` | Full contents of `~/.ssh/kotozumi_aur` (`-----BEGIN OPENSSH PRIVATE KEY----- ...`) |

#### B. First push to the AUR

`scripts/publish-aur.sh` verifies the official Ed25519 host fingerprint of `aur.archlinux.org` (`SHA256:RFzBCUItH9LZS0cKB5UE6ceAYhBD5C8GeOBip8Z11+4`), clones `ssh://aur@aur.archlinux.org/kotozumi-bin.git` (cloning a new package name on AUR initializes an empty repo for authenticated maintainers), and pushes `PKGBUILD` and `.SRCINFO` to `master`.

To update `packaging/aur/kotozumi-bin/` locally by hand:

```bash
scripts/update-aur.sh 1.4.0 <DEB_SHA256>
```

---

### 3. Winget Channel (`winget install Weirdtions.Kotozumi`)

`vedantmgoyal9/winget-releaser@main` automates subsequent updates, but **the first manifest must be submitted once to `microsoft/winget-pkgs`**:

1. Publish `v1.4.0` on GitHub first so `Kotozumi_1.4.0_x64-setup.exe` has a stable public download URL.
2. On Windows, install `wingetcreate` and submit the initial PR:
   ```powershell
   winget install Microsoft.WingetCreate
   wingetcreate new https://github.com/Weirdtions/kotozumi/releases/download/v1.4.0/Kotozumi_1.4.0_x64-setup.exe
   ```
   Use the exact package identifier **`Weirdtions.Kotozumi`**.
3. Once the initial PR is merged into `microsoft/winget-pkgs`:
   - Create a GitHub Personal Access Token (classic) with the `public_repo` scope (required to maintain your fork of `microsoft/winget-pkgs` and open automated PRs).
   - Add it under **Settings → Secrets and variables → Actions** as:

| Secret | Value |
|---|---|
| `WINGET_TOKEN` | GitHub PAT with `public_repo` scope |

---

## Repeatable Release Checklist

1. **Bump the version** (e.g. `1.2.0` → `1.4.0`) across all synchronized files:
   - `package.json`
   - `src-tauri/Cargo.toml`
   - `src-tauri/Cargo.lock` (updated by running `cargo check` in `src-tauri/`)
   - `src-tauri/tauri.conf.json`
   - `packaging/arch/PKGBUILD` (`pkgver=...`)
2. **Validate locally:**
   ```bash
   python3 scripts/check-version.py
   bash -n packaging/arch/PKGBUILD packaging/aur/kotozumi-bin/PKGBUILD scripts/*.sh
   pnpm tsc --noEmit && pnpm build
   (cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test)
   ```
3. **Commit and push the release tag:**
   ```bash
   git add -A
   git commit -m "release: v1.4.0"
   git tag v1.4.0
   git push origin main v1.4.0
   ```
4. **Wait for the `Draft release` workflow:**
   - Confirm that the `verify` job succeeds with all 4 installers (`amd64.deb`, `amd64.AppImage`, `x64-setup.exe`, `x64_en-US.msi`).
5. **Review and publish:**
   - Open the draft under **Releases**, copy the matching CHANGELOG.md entry with the release date and comparison baseline into the release notes, and click **Publish release**.
   - `Publish channels` runs automatically and updates **APT**, **pacman**, **AUR**, and **Winget**.
6. **Manually re-running a channel (after adding a secret or fixing a transient failure):**
   - Go to **Actions → Publish channels → Run workflow** and pass the published tag (e.g. `v1.4.0`, or leave blank to target the latest stable release).

---

## GitHub Actions Secrets Summary

| Secret | Channel | Required |
|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | Draft release | Contents of kotozumi.key |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Draft release | Required for an encrypted key |
| `GPG_PRIVATE_KEY` | APT and pacman | Enables both Pages jobs |
| `GPG_PASSPHRASE` | APT and pacman | Only if the GPG key is passphrase-protected |
| `AUR_SSH_PRIVATE_KEY` | AUR (`kotozumi-bin`) | Enables `publish-aur` |
| `WINGET_TOKEN` | Winget (`Weirdtions.Kotozumi`) | Enables `publish-winget` |
