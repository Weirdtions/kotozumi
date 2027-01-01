<p align="center">
  <img src="assets/kotozumi-icon.png" width="76" height="76" alt="Kotozumi icon">
</p>

<h1 align="center">Kotozumi — 言積み</h1>

<p align="center">
  A cross-platform desktop application (Linux / Wayland-Hyprland and Windows) to organize, launch, read, and mine Japanese Visual Novels with native integration for <strong>Jiten</strong>, <strong>Nagato 2.0</strong> (local Japanese OCR), and <strong>AnkiConnect</strong>.
</p>

---

## Key Features

| Module | Description |
|---|---|
| **Library & Jiten** | Responsive cover grid with local image caching, Jiten search by title or VNDB ID, difficulty badges, vocabulary coverage bars, and secure `X-Api-Key` storage in the OS keyring. |
| **Cross-Platform Launcher** | Direct native `.exe` execution on Windows and Linux support for `wine`, `umu-run`, and auto-discovered Steam Proton builds with `WINEPREFIX`, `LANG=ja_JP.UTF-8`, and `LC_ALL=ja_JP.UTF-8`. |
| **[Nagato 2.0](docs/OCR_BENCHMARK.md)** | `nagato-ocr-2.0` reads Japanese dialogue offline, uses Miyuki for contextual correction and maps each glyph to the in-game dictionary. |
| **[Haruhi 1.0](docs/HARUHI.md)** | `haruhi-intelligence-1.0` uses local sentence clues to rank dictionary senses. The Reader lists recurring names and suggests new words for mining from the current novel. |
| **Miyuki** | `miyuki-context` weighs visual confidence and sentence context to resolve ambiguous Japanese characters. |
| **Asakura** | `asakura-seg` combines Sudachi.rs and SudachiDict Core with Kotozumi’s rule-based deinflector to identify word boundaries and dictionary forms. |
| **Kyon · Reading telemetry** | `kyon-telemetry` tracks active reading time, character counts, live CPM/CPH, a 365-day activity heatmap, and streaks. It excludes idle gaps. |
| **Tsukasa · Offline dictionary** | `tsukasa-dict` shows definitions, furigana and cached Jiten ranks on `Shift + Hover`. It supports bundled JMdict and imported Yomitan dictionaries. |
| **Known Vocabulary** | Syncs `known_words` from AnkiConnect and Jiten, plus one-click manual overrides straight from the reader popup. |
| **One-Click Anki Mining** | Create Anki notes with `M` or a single click, 7-field flexible mapping, VN window screenshots (Hyprland `hyprctl` + `grim` / Win32 `PrintWindow`), and process audio slicing from an in-memory ring buffer (PipeWire / WASAPI → Opus with pure-Rust WAV fallback). |
| **Interactive Onboarding & Help** | 5-step first-run setup guide with visual workflow diagram, local OCR setup and dialogue area guidance, and an interactive `Shift + Hover` Japanese practice sentence. |
| **Kagami · Multi-device sync & backups** | `kagami-sync` provides deterministic local-first merging across **GitHub OAuth Device Flow + Private Gist** and **Synced Folders** (Syncthing/Drive/OneDrive/Nextcloud), automatic pre-migration SQLite backups, and portable `.kotozumi.json` export/import. See [docs/SYNC_SETUP.md](docs/SYNC_SETUP.md). |

---

## Installation

Open **Settings → Updates** in signed AppImage and Windows releases to check for updates. Close reading sessions before installing and restarting. Older builds without the public key need a one-time manual upgrade. Debian, pacman and AUR installations show the corresponding package manager command instead.

### Arch Linux / CachyOS

**Signed pacman repository (x86_64)**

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

This package conflicts with the AUR build. Choose one channel.

**Alternative binary install via AUR:**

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
3. **Use the bundled dictionary.**
   - JMdict (Japanese–English) is ready on first launch for profiles without a dictionary. The prebuilt SQLite data adds about 26.5 MB to the executable and 80 MB to the local profile. Existing dictionaries are preserved. Additional Yomitan dictionaries are optional.
   - Sudachi.rs analyzes each line offline. Hovering over た in 忘れたの？ selects 忘れた and looks up 忘れる. Hovering over の selects the final particle. The popup shows the component forms. Kotozumi’s rules supplement the analysis for contractions and provide a fallback if Sudachi is unavailable.
   - SudachiDict Core adds about 78 MiB compressed. Kotozumi unpacks and verifies it in the background under `runtime/sudachi` in the application data directory (about 193 MiB). The first lookup may take a few seconds while it finishes. No Python installation is required.
   - Use **Settings → Offline Dictionary → Download / update Global + VN** for Jiten frequency data. The in-game overlay reads the local cache. A dash indicates a missing rank.
4. **Press Play and read.**
   - Kotozumi opens the Reader for games with **Auto OCR** enabled (the default). Keep the game focused and its dialogue visible. On Hyprland, grim captures the visible screen region, including any overlapping windows. On Windows, capture uses the game client area. Switching away pauses recognition. Closing the Reader stops it.
   - Point at a Japanese word anywhere in the game window and hold **Shift**. Release it to dismiss the definition. Change the key to **Ctrl**, **Alt** or **Off** in **Reader → In-game dictionary & OCR → Apply**. On Linux the overlay requires Hyprland's Lua IPC with `hl.is_key_down`, a native Wayland session and gtk-layer-shell. For Windows use windowed or borderless mode.
   - While the definition is open, keep holding the lookup key and press **K** to mark the word as mastered locally or **B** to save it with its sentence. Open **Saved for mining** in the Reader to send a text-only note to Anki or remove the example. Saving the same spelling and reading again replaces its example. These shortcuts do not block the game from receiving the same keys.
   - Sync your Jiten vocabulary and import the frequency lists in Settings. Amber underlines mark new words in the Reader and across the focused game window while Auto OCR is active, even when the lookup key is off. Before your first Jiten sync, these hints use local Anki and manual vocabulary. After sync they also exclude Young, Mature, Mastered and ignored Jiten words.
   - The range controls **history and statistics**. New games default to the full window to include choices in the middle of the screen. For existing games, choose **Full window → Apply** or keep the narrower range to avoid recording menus. MeikiOCR locates each character, while Tesseract estimates positions for full-width type. Choose the game window in the toolbar if automatic selection misses it.
   - Stable Japanese lines enter your history automatically. Animated scenes, menus or fast transitions can produce errors. Delete incorrect lines in the Reader. Turn off Auto OCR for a single reviewed capture or to connect an optional WebSocket source manually. The toggle and range stay local to each game.
   - `nagato-ocr` runs locally on the CPU. The executable includes the detection and recognition models. Sudachi checks alternative kanji against the surrounding sentence. PP-OCRv6 rechecks up to four uncertain horizontal crops per frame, keeping the original pointer coordinates. No Python, GPU or network access is required. On Hyprland, install grim and hyprctl for capture.
   - If inference fails, the Reader switches to Tesseract and displays the fallback status. For this backup, install Tesseract on PATH. First fallback use downloads the [Japanese model](https://github.com/tesseract-ocr/tessdata_fast) into `runtime/ocr` and verifies SHA-256. Manual capture also retries with Tesseract if the selected area has no usable text. Automatic capture skips blank frames. Screenshots stay on the device.
5. **Configure AnkiConnect and start mining:**
   - With Anki running and [AnkiConnect](https://ankiweb.net/shared/info/2055492159) listening on `http://127.0.0.1:8765`, open **Settings → Anki Mining**.
   - Pick your target deck, note type, field mappings, and desired screenshot/audio options. Use **Test capture & audio** to preview media without creating a note.
   - In the Reader text history, hold **`Shift + Hover`** over any word to open the dictionary popup and press **`M`** (or click **Mine to Anki**) to create the card.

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
- Rust `>= 1.92` (stable toolchain with `clippy`)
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

# Generate the interactive benchmark report from archived predictions
python3 -B src-tauri/benchmarks/leaderboard.py

# KonaBench 1.0 for all seven engines, cursor lookup and SQLite
python3 -B src-tauri/benchmarks/run.py /tmp/kotozumi-results.json
python3 -B src-tauri/benchmarks/run.py --engine miyuki --details /tmp/miyuki.json.gz
python3 -B src-tauri/benchmarks/run.py --report --details docs/benchmarks/nagato-2.0-full.json.gz
python3 -B src-tauri/benchmarks/run.py --engine stress /tmp/stress.json.gz
python3 -B src-tauri/benchmarks/check.py --strict --target 90 docs/benchmarks/stress-v1.json.gz /tmp/stress.json.gz

# nagato-ocr accuracy and timing (see docs/OCR_BENCHMARK.md)
python3 scripts/ocr-bench.py
python3 scripts/ocr-bench.py --challenge

# Offline dictionary import & lookup latency benchmark
(cd src-tauri && cargo run --release --example dictionary_bench -- /path/to/jitendex.zip)
```

See [release benchmarks](docs/benchmarks.md) for prerequisites, the 300-sentence corpus, measured results and instructions to compare builds.

For multi-device sync configuration (GitHub Device Flow `KOTOZUMI_GITHUB_CLIENT_ID`, local sync folders, and portable `.kotozumi.json` backups), see [docs/SYNC_SETUP.md](docs/SYNC_SETUP.md).

For maintainer release procedures and distribution channel setup (GitHub Releases, APT, pacman, AUR, and Winget), see [docs/RELEASING.md](docs/RELEASING.md).

---

## License

The application code is licensed under the [MIT License](LICENSE).

[JMdict](https://www.edrdg.org/edrdg/licence.html) © Electronic Dictionary Research and Development Group, distributed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). The bundled data is a Japanese–English adaptation from [jmdict-simplified](https://github.com/scriptin/jmdict-simplified/releases/tag/3.6.2%2B20261228215504), dated 2026-12-28. Kotozumi expands spelling and reading pairs, groups glosses and indexes normalized terms. The derived SQLite dictionary retains CC BY-SA 4.0. Rebuild it with `python3 scripts/build-dictionary.py` from the repository root.


The [MeikiOCR](https://github.com/rtr46/meikiocr) models by rtr46 are distributed under LGPL-3.0. See [model sources, hashes and replacement instructions](src-tauri/resources/meiki/NOTICE.txt) and the [model license](src-tauri/resources/meiki/LGPL-3.0.txt). [ONNX Runtime](src-tauri/resources/meiki/ONNXRuntime.txt) is MIT licensed.


[Sudachi.rs and SudachiDict Core](src-tauri/resources/sudachi/NOTICE.txt) are distributed under [Apache 2.0](src-tauri/resources/sudachi/LICENSE-2.0.txt). See the [dictionary notices](src-tauri/resources/sudachi/LEGAL.txt) for third-party attributions.

The [PP-OCRv6 small recognition model](https://github.com/RapidAI/RapidOCR/blob/main/python/MODEL_LICENSES.md) is distributed under [Apache 2.0](src-tauri/resources/paddle/LICENSE-2.0.txt). See the [model origin and SHA-256](src-tauri/resources/paddle/NOTICE.txt).
