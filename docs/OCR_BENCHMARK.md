# nagato-ocr evaluation

**Nagato 2.0** is the display name of Kotozumi's local Japanese OCR engine. Its technical identifier is `nagato-ocr-2.0`. The Rust module uses `nagato_ocr` because Rust identifiers cannot contain hyphens. The UI, logs and benchmark runner read [the engine version](../src-tauri/nagato-ocr.version) independently of the app version. Update that file when releasing a new engine and keep historical scores tied to the version tested.

## Components

Kotozumi implements image preprocessing, crop selection, character alignment, contextual reranking, model selection and tracking across frames. The underlying weights come from the following projects.

| Component | Origin | Distribution |
|---|---|---|
| Text detection | MeikiOCR `detect.onnx` | Bundled |
| Horizontal recognition | MeikiOCR `horizontal.onnx` | Bundled |
| Vertical recognition | MeikiOCR `vertical.onnx` | Bundled |
| Second opinion | PaddleOCR `PP-OCRv6_rec_small.onnx` | Bundled |
| Fallback | Tesseract Japanese Fast `jpn.traineddata` | Downloaded on first fallback use |

Sudachi.rs and SudachiDict Core provide linguistic analysis. JMdict provides definitions. Tesseract Best and PP-OCRv4 were evaluated separately.

## nagato-ocr-2.0

Nagato 2.0 updates the Rust inference pipeline. All third-party weights, their licenses and the Tesseract fallback remain unchanged. No additional model download is required.

- MeikiOCR supplies character boxes. Small type, uncertain glyphs, quotation marks and irregular horizontal spacing can trigger a second read with PP-OCRv6 small. The budget remains four crops per frame. Weak kanji take precedence over optional checks when there are more regions than slots. Vertical recognition keeps its existing path.
- Beyond the original kanji check, the new verifier aligns both strings around a single edit. It can recover a missing glyph when there is room for a box and the surrounding text agrees. A paired quotation style change requires strong evidence for both marks. Tiny kanji have a separate confidence margin.
- Japanese sentence punctuation is rendered at full width. The engine estimates character pitch to distinguish full-width numbers and initials from narrow Latin runs. These are heuristics. The image alone may not uniquely identify a Unicode width.
- Adjacent fragments on one baseline can share a line. Overlapping suffixes are suppressed and character centers are translated into the merged box for pointer lookup.

See [KonaBench 1.0](benchmarks.md#nagato-20) for release results, limitations and raw predictions.

## Running the historical benchmark

Run `python3 scripts/ocr-bench.py` from the project root. The generator uses Pillow and Noto Sans/Serif CJK (Japanese face at TTC index 0). The Rust test uses the same bundled Meiki models, line filtering and history extraction as the Reader. No game, cloud service or display capture is required.

To inspect the images and raw predictions after the run, use an empty temporary directory.

```bash
export KOTO_BENCH="$(mktemp -d)"
python3 scripts/ocr-bench.py --generate "$KOTO_BENCH"
(cd src-tauri && cargo test --lib nagato_ocr::benchmark_pages -- --ignored)
python3 scripts/ocr-bench.py --report "$KOTO_BENCH/results.json"
```

## nagato-ocr-1.6

Meiki provides character boxes. PP-OCRv6 small verifies up to four uncertain horizontal crops per frame. The auxiliary recognizer uses the existing ONNX Runtime and a bundled 21,234,383-byte model. It can replace weak kanji only when the reading character counts agree, at least half the characters match, and the second prediction scores at least 0.85. Failure disables the auxiliary session and leaves Meiki active.

Miyuki (`miyuki-context`) compares competing kanji at the same position using visual confidence and sentence costs from Asakura (`asakura-seg`), which runs Sudachi.rs locally. It requires a longer recognized lexical unit, skips proper nouns identified by Sudachi and limits search to twelve substitutions per line. This safeguard applies to the lexical scoring stage only. Separate rules handle matching quotes, percentages following stat labels and explicit kana/kanji comparisons. No extra positions are inserted. Tesseract remains the fallback for a failed primary engine.

| CPU pipeline | Exact lines / 400 | Edits / 6098 | Exact at 10 px / 12 |
|---|---:|---:|---:|
| Meiki baseline | 378 | 33 | 6 |
| Tesseract Japanese fast | 200 | 1469 | 0 |
| Tesseract Japanese best | 200 | 1358 | 0 |
| PP-OCRv4 mobile Japanese | 275 | 510 | 4 |
| PP-OCRv6 small | 375 | 119 | 11 |
| Meiki with contextual rules and Sudachi only | 392 | 16 | 6 |
| **`nagato-ocr-1.6`** | **395** | **9** | **8** |

Standalone Paddle runs use RapidOCR's own layout order, while Tesseract uses Kotozumi's fallback preprocessing and filters. In particular, PP-OCRv6 read all eight vertical lines but returned them in a different order. The intermediate context-only build was measured before tightening the nested quote and script guards. Measurements are for the complete pipelines. No model was trained on these pages.

Warm median / p95 was 225 / 373 ms in the final debug run versus 190 / 320 ms previously. Standalone PP-OCRv6 measured 1088 / 2043 ms. Runs had different system loads and these numbers are indicative only. The final run missed one opening quote in dim text. Eight edits were in the 10 px group, including punctuation, a missing 朧 and 蘇 read as 降.

Run `python3 scripts/ocr-bench.py --challenge` to evaluate 36 additional sentences rendered four ways. This includes names, ambiguous glyphs, nested quotes and rare kanji. The previous build read 126/144 lines with 21 edits. The final build read 133/144 with 13 edits in 1660 characters. The challenge exposed a nested quote issue and was used to adjust that guard, so it is a regression set.

### Repeating alternative engine runs

Use the generated folder above. For Tesseract, set `KOTO_TESSDATA` to an absolute directory containing the desired `jpn.traineddata` when running the ignored Rust benchmark. The fast and best [Tesseract model files](https://github.com/tesseract-ocr/tessdata_best) used here had SHA-256 prefixes `1f5de9236d2e` and `36bdf9ac823f`. Unset the variable for normal runs.

The optional comparison tool needs RapidOCR and downloads its model files on first use. The desktop app does not use Python.

```bash
for version in 4 6; do
  uv run --python 3.12 --with rapidocr==3.10.1 --with onnxruntime==1.32.0 scripts/ocr-compare.py "$version" "$KOTO_BENCH"
  python3 scripts/ocr-bench.py --report "$KOTO_BENCH/paddle$version.json"
done
```

## Measurement

The suite contains 69 pages with 400 rendered lines and 112 distinct strings. Several fonts and treatments share the same reference lines. Sixty additional sentences use separate text to check generalization. The last eight pages stress 10 px fonts, low contrast, 3840 × 2160 resolution and the left edge. A separate page has colored shapes without text.

Character error rate is total Levenshtein distance divided by reference length after Unicode NFKC normalization and whitespace removal. It includes punctuation and penalizes wrong reading order. Exact line counts require the entire normalized line to be present as one recognized line. A page with an extra line incurs edit errors even if all reference lines are present.

## Historical comparison before contextual correction

Linux, Pillow 13.0.0, Arch noto-fonts-cjk 20240730-1, CPU inference, debug test profile. Both runs used identical generated PNGs. Results depend on font and rasterizer versions.

| Condition | Previous exact lines | Updated exact lines |
|---|---:|---:|
| Standard | 18/24 | 23/24 |
| Serif | 19/24 | 23/24 |
| 14 px | 12/24 | 23/24 |
| 18 px serif | 15/24 | 23/24 |
| Light background | 15/24 | 23/24 |
| Dim | 16/24 | 23/24 |
| Outlined | 10/24 | 23/24 |
| Italics | 17/24 | 22/24 |
| Menu | 10/12 | 12/12 |
| Vertical | 7/8 | 8/8 |
| Ruby scene | 19/24 | 23/24 |
| Dense | 16/24 | 23/24 |
| Mixed symbols | 6/8 | 7/8 |
| Noisy background | 13/24 | 23/24 |
| Additional sentences | 53/60 | 57/60 |
| 10 px | 1/12 | 6/12 |
| Very low contrast | 4/12 | 12/12 |
| UHD | 6/12 | 12/12 |
| Left edge | 10/12 | 12/12 |
| **Total** | **267/400** | **378/400** |
| **Character edits** | **223/6098** | **33/6098** |

The blank scene produced no text in either run. Warm median inference took 238 ms before and 190 ms after, with p95 of 409 and 320 ms. These are single-run observations under varying system load. They exclude capture, decoding, model startup and dictionary lookup.

## Experiments and limits

- Removing all horizontal padding reduced invented punctuation but clipped the first ま in an actual game screenshot. Unconditional padding on both axes introduced errors around ellipses. The selected crop tests for visible outlined strokes before extending the left edge.
- Resizing small glyphs with Triangle, Catmull-Rom and Lanczos3 showed a trade-off between exact lines and edit count. Lanczos3 with a one-pixel vertical margin recovered six complete 10 px lines. Two pixels reduced edit distance but recovered only five lines.
- Retrying isolated vertical glyphs left 夏 misread as 真. Reflowing the column into a horizontal strip gave the second recognizer neighboring glyphs while preserving pointer geometry.
- Ten-pixel text accounts for 17 of the remaining 33 edits. Eleven errors are repeated renderings of the same ambiguous ロ versus 口 example. Other errors include 珈, plus signs and quotation marks. That baseline had no contextual language correction. These results do not establish a ceiling or guarantee equivalent accuracy on new games.
- Five user-provided game screenshots were tested separately using the existing screenshot assertions for phrases and pointer hits. They are excluded from the synthetic scores. External UI text visible over a game may still enter full-window OCR.
