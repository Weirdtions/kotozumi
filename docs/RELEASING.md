# Guía de Release y Distribución — Kotozumi (言積み)

Este documento describe la configuración inicial de los canales de distribución y el flujo repetible para publicar cada versión de **Kotozumi** (`Weirdtions/kotozumi`).

---

## Arquitectura en dos etapas

El sistema de publicación evita releases rotos o canales desincronizados separando compilación y distribución en dos workflows:

1. **Etapa 1 — `.github/workflows/release.yml`** (se dispara al hacer `push` de un tag `v*` o manualmente vía `workflow_dispatch`):
   - Valida que la versión coincida en `package.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json` y `packaging/arch/PKGBUILD` (`scripts/check-version.py`).
   - Compila en paralelo **Windows x64** (`nsis`, `msi`) y **Linux amd64** (`appimage`, `deb`) con `tauri-apps/tauri-action@v1`.
   - Sube los 4 instaladores a un único **Draft Release** y verifica su integridad en el job `verify`:
     - `Kotozumi_<ver>_amd64.deb`
     - `Kotozumi_<ver>_amd64.AppImage`
     - `Kotozumi_<ver>_x64-setup.exe`
     - `Kotozumi_<ver>_x64_en-US.msi`
2. **Etapa 2 — `.github/workflows/publish-channels.yml`** (se dispara automáticamente al pulsar **Publish release** en GitHub, o manualmente vía `workflow_dispatch`):
   - Ejecuta tres jobs independientes en paralelo: **`publish-apt-repo`**, **`publish-aur`** y **`publish-winget`**.
   - Cada job comprueba si su secreto existe; si falta, escribe un aviso limpio en el *Job Summary* y termina sin bloquear a los demás canales.

---

## Configuración inicial por canal (solo la primera vez)

### 1. Repositorio APT en GitHub Pages (`sudo apt install kotozumi`)

#### A. Generar la clave GPG de firma

```bash
gpg --full-generate-key
```

Recomendación: elige **ECC (sign and encrypt)** o **RSA 4096**, sin expiración (o con recordatorio de renovación), nombre `Kotozumi Release Signing`, y define una passphrase segura.

Obtén el *fingerprint* y exporta la clave privada en formato ASCII armor:

```bash
gpg --list-secret-keys --keyid-format=long
gpg --armor --export-secret-keys <FINGERPRINT>
```

#### B. Cargar secretos en GitHub

En **Settings → Secrets and variables → Actions** del repositorio `Weirdtions/kotozumi`, añade:

| Secreto | Valor |
|---|---|
| `GPG_PRIVATE_KEY` | Bloque completo `-----BEGIN PGP PRIVATE KEY BLOCK----- ... -----END PGP PRIVATE KEY BLOCK-----` |
| `GPG_PASSPHRASE` | Passphrase de la clave GPG (opcional si la clave no tiene contraseña) |

#### C. Activar GitHub Pages

1. Tras publicar tu primer release (`v1.0.0`), el job `publish-apt-repo` creará automáticamente la rama huérfana `gh-pages` con `pool/`, `dists/stable/` (`Packages`, `Packages.gz`, `Release`, `InRelease`, `Release.gpg`), la clave pública `kotozumi.gpg` y `index.html`.
2. Ve a **Settings → Pages**:
   - **Source:** `Deploy from a branch`
   - **Branch:** `gh-pages` · **Folder:** `/ (root)` → **Save**.
3. Como un `push` con `GITHUB_TOKEN` no dispara automáticamente la compilación de Pages, `publish-channels.yml` ejecuta `POST /repos/$GITHUB_REPOSITORY/pages/builds` cuando detecta que Pages ya está configurado en `gh-pages`. En la primera activación, vuelve a lanzar `Publish channels` manualmente con `workflow_dispatch` (o espera a que GitHub termine el despliegue inicial al guardar la configuración de Pages).
4. Comprueba que `https://weirdtions.github.io/kotozumi/kotozumi.gpg` responde con HTTP 200.

---

### 2. Paquete binario en AUR (`paru -S kotozumi-bin`)

#### A. Generar una clave SSH dedicada para el AUR

```bash
ssh-keygen -t ed25519 -C "kotozumi-aur-ci" -f ~/.ssh/kotozumi_aur -N ""
cat ~/.ssh/kotozumi_aur.pub
```

1. Inicia sesión en [aur.archlinux.org](https://aur.archlinux.org/) → **My Account** y pega la clave pública (`kotozumi_aur.pub`) en *SSH Public Key*.
2. En **Settings → Secrets and variables → Actions** de GitHub, añade:

| Secreto | Valor |
|---|---|
| `AUR_SSH_PRIVATE_KEY` | Contenido completo de `~/.ssh/kotozumi_aur` (`-----BEGIN OPENSSH PRIVATE KEY----- ...`) |

#### B. Verificar el primer push al AUR

El script `scripts/publish-aur.sh` valida el fingerprint Ed25519 oficial de `aur.archlinux.org` (`SHA256:RFzBCUItH9LZS0cKB5UE6ceAYhBD5C8GeOBip8Z11+4`), clona `ssh://aur@aur.archlinux.org/kotozumi-bin.git` (en el AUR, clonar un paquete inexistente inicializa el repositorio vacío si tu cuenta está autenticada) y hace `push` de `PKGBUILD` y `.SRCINFO` a `master`.

Si prefieres actualizar `packaging/aur/kotozumi-bin/` localmente antes de un commit manual:

```bash
scripts/update-aur.sh 1.0.0 <SHA256_DEL_DEB>
```

---

### 3. Canal Winget (`winget install Weirdtions.Kotozumi`)

`vedantmgoyal9/winget-releaser@main` automatiza las actualizaciones de versiones posteriores, pero **la primera versión (`1.0.0`) requiere registrar el paquete inicial en `microsoft/winget-pkgs`**:

1. Publica primero el release `v1.0.0` en GitHub para que `Kotozumi_1.0.0_x64-setup.exe` tenga una URL pública estable.
2. En una máquina Windows, instala `wingetcreate` y crea el PR inicial:
   ```powershell
   winget install Microsoft.WingetCreate
   wingetcreate new https://github.com/Weirdtions/kotozumi/releases/download/v1.0.0/Kotozumi_1.0.0_x64-setup.exe
   ```
   Usa como identificador exacto **`Weirdtions.Kotozumi`**.
3. Una vez fusionado el PR inicial en `microsoft/winget-pkgs`:
   - Crea un Personal Access Token (classic) en GitHub con permiso `public_repo` (necesario para hacer fork de `microsoft/winget-pkgs` y abrir PRs automáticos).
   - Añádelo en **Settings → Secrets and variables → Actions** como:

| Secreto | Valor |
|---|---|
| `WINGET_TOKEN` | GitHub PAT con scope `public_repo` |

---

## Flujo paso a paso para cada nuevo release

1. **Actualiza la versión** (ej. `1.0.0` → `1.1.0`) en todos los archivos sincronizados:
   - `package.json`
   - `src-tauri/Cargo.toml`
   - `src-tauri/Cargo.lock` (se actualiza ejecutando `cargo check` en `src-tauri/`)
   - `src-tauri/tauri.conf.json`
   - `packaging/arch/PKGBUILD` (`pkgver=...`)
2. **Valida localmente:**
   ```bash
   python3 scripts/check-version.py
   bash -n packaging/arch/PKGBUILD packaging/aur/kotozumi-bin/PKGBUILD scripts/*.sh
   pnpm tsc --noEmit && pnpm build
   (cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test)
   ```
3. **Crea el commit y etiqueta el release:**
   ```bash
   git add -A
   git commit -m "release: v1.0.0"
   git tag v1.0.0
   git push origin main v1.0.0
   ```
4. **Espera a que termine el workflow `Draft release`:**
   - Verifica que el job `verify` pase en verde confirmando los 4 artefactos (`amd64.deb`, `amd64.AppImage`, `x64-setup.exe`, `x64_en-US.msi`).
5. **Revisa y publica:**
   - Abre el borrador en **Releases**, añade o pule las notas de cambios y pulsa **Publish release**.
   - Se disparará automáticamente `Publish channels` actualizando **APT**, **AUR** y **Winget**.
6. **Re-ejecución manual de un canal (si falló o acabas de añadir un secreto):**
   - Ve a **Actions → Publish channels → Run workflow** e indica el tag (ej. `v1.0.0`, o déjalo vacío para tomar la última release estable publicada).

---

## Resumen de secretos de GitHub Actions

| Secreto | Canal | Obligatorio |
|---|---|---|
| `GPG_PRIVATE_KEY` | APT (GitHub Pages) | Para activar `publish-apt-repo` |
| `GPG_PASSPHRASE` | APT (GitHub Pages) | Solo si la clave GPG tiene contraseña |
| `AUR_SSH_PRIVATE_KEY` | AUR (`kotozumi-bin`) | Para activar `publish-aur` |
| `WINGET_TOKEN` | Winget (`Weirdtions.Kotozumi`) | Para activar `publish-winget` |
