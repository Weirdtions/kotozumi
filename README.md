<p align="center">
  <img src="assets/kotozumi-icon.png" width="76" height="76" alt="Kotozumi icon">
</p>

<h1 align="center">Kotozumi — 言積み</h1>

<p align="center">
  A cross-platform desktop application (Linux / Wayland-Hyprland and Windows) to organize, launch, read, and mine Japanese Visual Novels with native integration for <strong>Jiten</strong>, <strong>WebSocket texthookers</strong>, and <strong>AnkiConnect</strong>.
</p>

---

## Key Features

| Module | Description |
|---|---|
| **Library & Jiten** | Responsive cover grid with local image caching, Jiten search by title or VNDB ID, difficulty badges, vocabulary coverage bars, and secure `X-Api-Key` storage in the OS keyring. |
| **Cross-Platform Launcher** | Direct native `.exe` execution on Windows and Linux support for `wine`, `umu-run`, and auto-discovered Steam Proton builds with `WINEPREFIX`, `LANG=ja_JP.UTF-8`, and `LC_ALL=ja_JP.UTF-8`. |
| **Reader & AFK Telemetry** | Dedicated `Kotozumi Reader` secondary window connected over WebSocket to LunaTranslator/Textractor, with deduplication, accurate Japanese reading-character counting, AFK pause detection, live CPM/CPH, 365-day activity heatmap, and streaks. |
| **Offline Dictionary (< 5 ms)** | Yomitan ZIP dictionary importer (Jitendex/JMdict), one-click Jiten frequency downloads (Global + VN), pure-Rust Japanese deinflector, and an interactive `Shift + Hover` lookup popup. |
| **Known Vocabulary** | Syncs `known_words` from AnkiConnect and Jiten, plus one-click manual overrides straight from the reader popup. |
| **One-Click Anki Mining** | Create Anki notes with `M` or a single click, 7-field flexible mapping, VN window screenshots (Hyprland `hyprctl` + `grim` / Win32 `PrintWindow`), and process audio slicing from an in-memory ring buffer (PipeWire / WASAPI → Opus with pure-Rust WAV fallback). |
| **Interactive Onboarding & Help** | 5-step first-run setup guide with visual workflow diagram, OS-specific Linux (Wine/Proton) and Windows texthooker instructions, WebSocket presets with live connection testing, and an interactive `Shift + Hover` Japanese practice sentence. |
| **Multi-Device Sync & Backups** | Local-first deterministic merge engine across **GitHub OAuth Device Flow + Private Gist** and **Synced Folders** (Syncthing/Drive/OneDrive/Nextcloud), automatic pre-migration SQLite backups, and portable `.kotozumi.json` export/import. See [docs/SYNC_SETUP.md](docs/SYNC_SETUP.md). |

---

## Installation

### Arch Linux / CachyOS

**Fast binary install via AUR:**

```bash
paru -S kotozumi-bin
```

*(Also compatible with `yay -S kotozumi-bin`.)*

**Build locally from source:**

```bash
git clone https://github.com/Weirdtions/kotozumi.git
cd kotozumi/packaging/arch
makepkg -si
```

---

### Ubuntu / Debian (APT Repository on GitHub Pages)

Add the signed GPG key and official APT source:

```bash
curl -fsSL https://weirdtions.github.io/kotozumi/kotozumi.gpg | sudo tee /usr/share/keyrings/kotozumi.gpg >/dev/null
echo 'deb [arch=amd64 signed-by=/usr/share/keyrings/kotozumi.gpg] https://weirdtions.github.io/kotozumi stable main' | sudo tee /etc/apt/sources.list.d/kotozumi.list >/dev/null
sudo apt update && sudo apt install kotozumi
```

---

### Windows 10 / 11

**Via Winget:**

```powershell
winget install Weirdtions.Kotozumi
```

**Direct installers:** download `Kotozumi_1.2.0_x64-setup.exe` (NSIS per-user installer) or `Kotozumi_1.2.0_x64_en-US.msi` from [GitHub Releases](https://github.com/Weirdtions/kotozumi/releases).

---

### Portable Linux (AppImage)

Download `Kotozumi_1.2.0_amd64.AppImage` from [GitHub Releases](https://github.com/Weirdtions/kotozumi/releases) and run it directly:

```bash
chmod +x Kotozumi_1.2.0_amd64.AppImage
./Kotozumi_1.2.0_amd64.AppImage
```

> **Note for local AppImage builds on Arch / CachyOS:** `linuxdeploy` may fail while running `strip` against recent Arch binaries. When building an AppImage locally on Arch, run:
> ```bash
> NO_STRIP=true pnpm tauri build --bundles appimage
> ```

---

## Quick Start

1. **Connect your Jiten account (optional, recommended):**
   Open **Settings → Jiten Integration**, paste your `X-Api-Key` (`ak_...`), and click **Save & verify**. The key is stored exclusively in your OS keyring.
2. **Add your first Visual Novel:**
   Choose **Library → Add VN → Import from Steam** and search your installed games. Select the main Windows executable if several are listed. Kotozumi looks up the title in Jiten. For a non-Steam game, choose its local executable and optionally set the Wine runner and prefix. These bindings stay on this device.
3. **Install the offline dictionary and frequencies:**
   - Download [Jitendex in Yomitan (.zip) format](https://jitendex.org/pages/downloads.html).
   - Open **Settings → Offline Dictionary**, import the `.zip`, and click **Download / update Global + VN** to load Jiten's frequency lists.
4. **Install the text engine and press Play.**
   - Use step 2 of the setup guide to install [LunaTranslator](https://github.com/HIllya51/LunaTranslator/releases). Kotozumi verifies the release digest, installs x64 first and downloads x86 on demand. It confines the managed network service to loopback and disables automatic translation and upstream self-updates in that copy. Update it from Settings.
   - For Steam on Linux, enable Proton under **Properties → Compatibility** and run the game once in Steam. Kotozumi uses the same prefix and tries the assigned Proton build before `protontricks-launch`.
   - Press **Play**. In LunaTranslator click the **chain** beside the gamepad and select the game executable. Advance two lines, open the **list** beside the chain and check the row that follows the dialogue. The welcome message alone does not indicate that the game is linked. The managed copy uses Kotozumi's UI language on its next launch.
   - **Local OCR** works independently of LunaTranslator during a reading session. Install the Tesseract CLI on your PATH. On Hyprland you also need grim. In the Reader select the game window, open **Local OCR**, click **Capture in 3 s** and bring the game into view. Keep the dialogue unobstructed because grim captures the visible screen region. The default band spans 75–90% of the window height and the middle 80% of its width, optimized for light horizontal text on a dark background. Review the result before adding it to history. This is a single capture per click. Avoid adding lines already received over WebSocket.
   - First use downloads the [Japanese Tesseract model](https://github.com/tesseract-ocr/tessdata_fast) (Apache-2.0) into the app data folder under `runtime/ocr` and verifies its SHA-256. Later captures work offline. No screenshot is uploaded.
   - To keep using an external tool, turn off automatic launch in Settings or edit an individual VN. Choose a WebSocket preset under Advanced options. The managed endpoint defaults to `ws://127.0.0.1:2333/api/ws/text/origin`.
5. **Configure AnkiConnect and start mining:**
   - With Anki running and [AnkiConnect](https://ankiweb.net/shared/info/2055492159) listening on `http://127.0.0.1:8765`, open **Settings → Anki Mining**.
   - Pick your target deck, note type, field mappings, and desired screenshot/audio options. Use **Test capture & audio** to preview media without creating a note.
   - While reading, hold **`Shift + Hover`** over any word to open the dictionary popup and press **`M`** (or click **Mine to Anki**) to create the card.

---

## Hyprland Integration

Kotozumi ships ready-to-use window rules that position `Kotozumi Reader` as a right-hand floating side panel without stealing focus from your Visual Novel:

- **Hyprland v0.53+ (`hyprlang`, `windowrule { ... }` syntax):** add to your `~/.config/hypr/hyprland.conf`:
  ```conf
  source = /path/to/kotozumi/packaging/hyprland/kotozumi.conf
  ```
- **Hyprland Lua configuration (v0.57+):** see the equivalent config in [packaging/hyprland/kotozumi.lua](packaging/hyprland/kotozumi.lua).

Both files include commented alternatives for a dedicated tiled workspace (`workspace 8 silent`) and a special workspace toggle (`SUPER + R`), plus notes on adjusting `size` and `move` for Waybar or Quickshell.

---

## Development & Testing

### Prerequisites
- Rust `>= 1.82` (stable toolchain with `clippy`)
- Node.js `>= 22` and `pnpm`
- Native Tauri v2 dependencies on Linux (`webkit2gtk-4.1`, `gtk3`, `libsecret`, `libsoup3`, `librsvg`, `openssl`, `pkgconf`)

### Common Commands

```bash
# Install frontend dependencies
pnpm install

# Run in development mode (hot reload + native Tauri window)
pnpm tauri dev

# Frontend typecheck and production bundle
pnpm tsc --noEmit && pnpm build

# Rust check, strict clippy lints, and unit/integration tests
(cd src-tauri && cargo check --all-targets && cargo clippy --all-targets -- -D warnings && cargo test)

# Offline dictionary import & lookup latency benchmark
(cd src-tauri && cargo run --release --example dictionary_bench -- /path/to/jitendex.zip)
```

For multi-device sync configuration (GitHub Device Flow `KOTOZUMI_GITHUB_CLIENT_ID`, local sync folders, and portable `.kotozumi.json` backups), see [docs/SYNC_SETUP.md](docs/SYNC_SETUP.md).

For maintainer release procedures and distribution channel setup (GitHub Releases, APT, AUR, and Winget), see [docs/RELEASING.md](docs/RELEASING.md).

---

## License

Licensed under the [MIT License](LICENSE).
