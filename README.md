<p align="center">
  <img src="assets/kotozumi-icon.png" width="76" height="76" alt="Kotozumi icon">
</p>

<h1 align="center">Kotozumi — 言積み</h1>

<p align="center">
  Read Japanese visual novels on Windows and Linux. Look up words in the game, save sentences to Anki and track your reading progress.
</p>

<p align="center">
  <a href="https://github.com/Weirdtions/kotozumi/releases/latest">Download</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="docs/benchmarks.md">Benchmarks</a>
</p>

## Installation

Download one **x86-64** file from the [latest release](https://github.com/Weirdtions/kotozumi/releases/latest). No account or API key is required.

| Platform | File | How to install |
|---|---|---|
| Windows 10 / 11 | `-setup.exe` or `.msi` | Run either installer. The EXE installs for the current user. |
| Linux, including Arch and CachyOS | `.AppImage` | Make the file executable in its properties, then launch it. |
| Debian / Ubuntu | `.deb` | From the download directory, run `sudo apt install ./Kotozumi_VERSION_amd64.deb` with the downloaded filename. |

This guide covers **v1.4.0**. If the latest release still shows v1.2.0, build from source to try the new OCR and dictionary. Upgrading from v1.2.0 requires one manual install. Later signed Windows and AppImage builds can check for updates in **Settings → Updates**.

<details>
<summary>Build an Arch Linux / CachyOS package from source</summary>

Run these commands as a regular user. This builds the current branch locally and installs the resulting package with pacman.

```bash
sudo pacman -Syu --needed base-devel git
git clone https://github.com/Weirdtions/kotozumi.git
cd kotozumi/packaging/arch
makepkg -si
```

</details>

## Quick start

1. **Add a game.** Open **Library → Add VN**. Import from Steam or select the game's executable. On Linux, use Steam Proton or choose your Wine runner and prefix.
2. **Press Play.** Keep the game focused and its text visible. Nagato 2.0 reads Japanese on your CPU and adds dialogue to the Reader. Adjust the history range to exclude menus. The in-game dictionary still covers the whole game window.
3. **Look up a word.** Hold **Shift** over Japanese text in the game or Reader to see definitions and furigana. The Japanese–English dictionary and OCR models are included and work offline.
4. **Save vocabulary.** With the in-game definition open, press **K** to mark a word as mastered or **B** to save it with its sentence. In the Reader, press **M** with the dictionary open to create an Anki note after setup.

**Windows** — Use windowed or borderless mode for the overlay.

**Linux** — Use native Wayland with Hyprland, `grim`, `hyprctl` and `gtk-layer-shell`. The overlay requires Hyprland Lua IPC with `hl.is_key_down`. Keep other windows clear of the dialogue. Optional Reader panel rules are available for [Hyprlang](packaging/hyprland/kotozumi.conf) and [Lua](packaging/hyprland/kotozumi.lua).

## Optional integrations

- **Jiten** — Add your personal API key in Settings to sync vocabulary and coverage. Download Global and VN frequency lists under **Offline Dictionary** for in-game ranks.
- **Anki** — Install [AnkiConnect](https://ankiweb.net/shared/info/2055492159), keep Anki running and choose your deck, note type and fields in **Settings → Anki Mining**. Test screenshot and audio capture before mining.
- **Sync and backups** — Keep your profile local, use a shared folder or sign in with GitHub. See the [sync guide](docs/SYNC_SETUP.md).

## Development

Use Rust 1.92 or later, Node.js 24, pnpm and the [native build dependencies](.github/actions/setup-build/action.yml). From the repository root, run

```bash
pnpm install --frozen-lockfile
pnpm tauri dev
```

To check a change, run

```bash
pnpm tsc --noEmit && pnpm build
(cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test)
```

[OCR and model sources](docs/OCR_BENCHMARK.md) · [Haruhi](docs/HARUHI.md) · [KonaBench](docs/benchmarks.md) · [Release guide](docs/RELEASING.md)

## License

The application code is licensed under the [MIT License](LICENSE).

[JMdict](https://www.edrdg.org/edrdg/licence.html) © Electronic Dictionary Research and Development Group, distributed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). The bundled data is a Japanese–English adaptation from [jmdict-simplified](https://github.com/scriptin/jmdict-simplified/releases/tag/3.6.2%2B20261228215504), dated 2026-12-28. Kotozumi expands spelling and reading pairs, groups glosses and indexes normalized terms. The derived SQLite dictionary retains CC BY-SA 4.0. Rebuild it with `python3 scripts/build-dictionary.py` from the repository root.

The [MeikiOCR](https://github.com/rtr46/meikiocr) models by rtr46 are distributed under LGPL-3.0. See [model sources, hashes and replacement instructions](src-tauri/resources/meiki/NOTICE.txt) and the [model license](src-tauri/resources/meiki/LGPL-3.0.txt). [ONNX Runtime](src-tauri/resources/meiki/ONNXRuntime.txt) is MIT licensed.

[Sudachi.rs and SudachiDict Core](src-tauri/resources/sudachi/NOTICE.txt) are distributed under [Apache 2.0](src-tauri/resources/sudachi/LICENSE-2.0.txt). See the [dictionary notices](src-tauri/resources/sudachi/LEGAL.txt) for third-party attributions.

The [PP-OCRv6 small recognition model](https://github.com/RapidAI/RapidOCR/blob/main/python/MODEL_LICENSES.md) is distributed under [Apache 2.0](src-tauri/resources/paddle/LICENSE-2.0.txt). See the [model origin and SHA-256](src-tauri/resources/paddle/NOTICE.txt).
