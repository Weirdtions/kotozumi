# Changelog

## 1.4.0 — Unreleased

Changes since the published [v1.2.0](https://github.com/Weirdtions/kotozumi/releases/tag/v1.2.0). The 1.3.0 development snapshot was never published.

- **Signed updates.** Windows and AppImage release builds verify the update manifest and installer before installation. Users coming from v1.2.0 must install this release manually once. Package manager installations use their own update channel.
- **Linux distribution.** The release workflow prepares an Arch package and supports signed pacman and APT repositories on GitHub Pages. These channels require separate maintainer setup.

- **KonaBench 1.0.** The [release suite](docs/benchmarks.md) now scores all seven engines separately, replays historical OCR tests and checks quality regressions by category. An [offline chart](docs/benchmark.html) compares Nagato 2.0 with eight archived OCR pipelines and five reconstructed snapshots, with search and filters by family or model. The strict mode checks individual regressions and requires exact dialogue across five renderings. Benchmark instrumentation is excluded from normal builds.
- **Reader performance.** Nagato resizes frames with less temporary memory. Tsukasa skips redundant prefix queries and Asakura reuses its deinflection candidates. Automatic migration 0005 adds indexes for faster vocabulary counts and recent history, using about 1.84 MiB more space in the [benchmark fixture](docs/benchmarks.md). No model downloads or manual steps are required.
- **[Haruhi 1.0](docs/HARUHI.md)** (`haruhi-intelligence-1.0`) adds offline context clues to dictionary lookups in the Reader and game overlay. With a novel selected, expand Haruhi in the Reader to review possible names and save repeated unfamiliar words for mining. The panel uses up to 300 recent local lines per novel. It requires no new model downloads or database migration. Context clues are heuristic and work best with the bundled English JMdict.
- **Component names.** Settings and statistics now identify Miyuki (contextual OCR correction), Asakura (segmentation and deinflection), Tsukasa (dictionary and furigana), Kyon (reading telemetry) and Kagami (multi-device sync). These names do not change model weights or require a profile migration.
- **Japanese segmentation.** Sudachi.rs with bundled SudachiDict Core identifies boundaries, lemmas and proper nouns. The Reader and in-game overlay show grouped inflections and preserve dictionary expressions. The rule-based deinflector handles additional conjugations and serves as a fallback.
- **Choices and dictionary context.** Long ellipses no longer lower OCR confidence for an entire choice. New games record the full window by default. The Reader and overlay keep unlisted katakana labels together and separate past-tense verbs from sentence-final の.
- **Reading long passages.** OCR straightens italic lines independently on dark pages so upright titles and signatures keep their original shape. The in-game dictionary and Reader popup now expand to 620 px and display small furigana above kanji groups.

- **In-game lookup.** Hold Shift, Ctrl or Alt over recognized Japanese text anywhere in the game. The popup uses local JMdict definitions and cached Jiten ranks. Auto OCR now filters low-confidence lines and separates screen recognition from the history range.
- **Bundled dictionary.** Empty profiles receive a preindexed Japanese–English JMdict during startup.
- **Automatic dialogue reading.** Press Play to open the Reader. Kotozumi watches the focused game's dialogue region, waits for stable text and adds new Japanese lines to history, reading statistics and dictionary lookup. Animated backgrounds trigger a second recognition check.
- **Per-game controls.** Save the vertical reading range, enable or disable Auto OCR, and select a window manually if automatic selection fails. The existing per-game automatic launch flag now controls OCR. Switch away to pause or close the Reader to stop.
- **Nagato 2.0.** The local OCR engine now has its own version, `nagato-ocr-2.0`, shown in the Reader, Settings and onboarding. It combines MeikiOCR character positions, contextual correction with Sudachi and selective verification with PP-OCRv6 small. Compared with Nagato 1.6, the new Rust pipeline recovers missing characters, reconciles split lines and restores Japanese punctuation and character widths with the same weights. The auxiliary model takes about 20 MiB and ships with the app. The Reader indicates when it switches to Tesseract as a fallback. See the [OCR benchmark and model inventory](docs/OCR_BENCHMARK.md).
- **Simpler setup.** Updated the setup guide, settings and Reader in English, Spanish and Japanese. Removed the managed LunaTranslator installer, startup, configuration and restart flow. Existing installations are left untouched. WebSocket input remains an optional manual source when Auto OCR is off.

### Since the 1.2.0 release tag

- **1.2.1** adapted the library and Reader to narrower windows and improved Steam compatibility detection.
- **1.2.2** added compact window controls, single-frame local OCR and editable previews. Those previews remain available with Auto OCR disabled.
