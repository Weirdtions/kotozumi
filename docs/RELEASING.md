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
2. **Stage 2 — `.github/workflows/publish-channels.yml`** (triggered automatically when clicking **Publish release** on GitHub, or manually via `workflow_dispatch`):
   - Runs three independent jobs in parallel: **`publish-apt-repo`**, **`publish-aur`**, and **`publish-winget`**.
   - Each job checks whether its required secret is configured; if missing, it writes a clean notice to the Job Summary and skips without blocking the other channels.

---

## One-Time Channel Setup

### 1. APT Repository on GitHub Pages (`sudo apt install kotozumi`)

#### A. Generate a GPG signing key

```bash
gpg --full-generate-key
```

Recommended settings: **ECC (sign and encrypt)** or **RSA 4096**, no expiration (or a scheduled renewal reminder), real name `Kotozumi Release Signing`, and a strong passphrase.

Retrieve the fingerprint and export the ASCII-armored private key:

```bash
gpg --list-secret-keys --keyid-format=long
gpg --armor --export-secret-keys <FINGERPRINT>
```

#### B. Add GitHub Actions secrets

Under **Settings → Secrets and variables → Actions** in `Weirdtions/kotozumi`, add:

| Secret | Value |
|---|---|
| `GPG_PRIVATE_KEY` | Full `-----BEGIN PGP PRIVATE KEY BLOCK----- ... -----END PGP PRIVATE KEY BLOCK-----` block |
| `GPG_PASSPHRASE` | GPG key passphrase (optional if the key has no passphrase) |

#### C. Enable GitHub Pages

1. Once you publish your first release (`v1.0.0`), the `publish-apt-repo` job creates the orphan `gh-pages` branch containing `pool/`, `dists/stable/` (`Packages`, `Packages.gz`, `Release`, `InRelease`, `Release.gpg`), the exported public key `kotozumi.gpg`, and `index.html`.
2. Open **Settings → Pages**:
   - **Source:** `Deploy from a branch`
   - **Branch:** `gh-pages` · **Folder:** `/ (root)` → **Save**.
3. Because pushes authenticated with `GITHUB_TOKEN` do not trigger GitHub Pages builds automatically, `publish-channels.yml` calls `POST /repos/$GITHUB_REPOSITORY/pages/builds` whenever Pages is configured on `gh-pages`. After enabling Pages for the first time, re-run `Publish channels` via `workflow_dispatch` (or wait for the initial build triggered when saving Pages settings).
4. Verify that `https://weirdtions.github.io/kotozumi/kotozumi.gpg` returns HTTP 200.

---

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
scripts/update-aur.sh 1.0.0 <DEB_SHA256>
```

---

### 3. Winget Channel (`winget install Weirdtions.Kotozumi`)

`vedantmgoyal9/winget-releaser@main` automates subsequent updates, but **the first release (`1.0.0`) must be submitted once to `microsoft/winget-pkgs`**:

1. Publish `v1.0.0` on GitHub first so `Kotozumi_1.0.0_x64-setup.exe` has a stable public download URL.
2. On Windows, install `wingetcreate` and submit the initial PR:
   ```powershell
   winget install Microsoft.WingetCreate
   wingetcreate new https://github.com/Weirdtions/kotozumi/releases/download/v1.0.0/Kotozumi_1.0.0_x64-setup.exe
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

1. **Bump the version** (e.g. `1.0.0` → `1.1.0`) across all synchronized files:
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
   git commit -m "release: v1.0.0"
   git tag v1.0.0
   git push origin main v1.0.0
   ```
4. **Wait for the `Draft release` workflow:**
   - Confirm that the `verify` job succeeds with all 4 installers (`amd64.deb`, `amd64.AppImage`, `x64-setup.exe`, `x64_en-US.msi`).
5. **Review and publish:**
   - Open the draft under **Releases**, review/edit the release notes, and click **Publish release**.
   - `Publish channels` runs automatically and updates **APT**, **AUR**, and **Winget**.
6. **Manually re-running a channel (after adding a secret or fixing a transient failure):**
   - Go to **Actions → Publish channels → Run workflow** and pass the published tag (e.g. `v1.0.0`, or leave blank to target the latest stable release).

---

## GitHub Actions Secrets Summary

| Secret | Channel | Required |
|---|---|---|
| `GPG_PRIVATE_KEY` | APT (GitHub Pages) | Enables `publish-apt-repo` |
| `GPG_PASSPHRASE` | APT (GitHub Pages) | Only if the GPG key is passphrase-protected |
| `AUR_SSH_PRIVATE_KEY` | AUR (`kotozumi-bin`) | Enables `publish-aur` |
| `WINGET_TOKEN` | Winget (`Weirdtions.Kotozumi`) | Enables `publish-winget` |
