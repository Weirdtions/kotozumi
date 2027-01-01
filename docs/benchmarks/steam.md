# KonaBench 1.0 · Steam field test

2027-01-01 · Nagato 2.0 (`nagato-ocr-2.0`) · [Manifest](../../src-tauri/benchmarks/steam.json) · [Measured results](nagato-2.0-steam.json)

34 Japanese passages from 11 visual novels and narrative adventures, plus 12 no-dialogue controls. The input is the original full Steam store JPEG, without cropping, at 1280×720 through 1920×1080. The sample includes 4:3 and 16:10 images. No earlier user attachments were reused. The manually selected sample favors readable Japanese scenes and is too small for rankings or population estimates. It measures static promotional frames, not live capture, animation, mouse position, or game-specific dialogue filtering.

| Source | Frames | Literal | NFKC | Letters and numbers | Only target |
|---|---:|---:|---:|---:|---:|
| [ATRI](https://store.steampowered.com/app/1230140/) | 2 | 2 | 2 | 2 | 0 |
| [Paranormasight](https://store.steampowered.com/app/2106840/) | 3 | 2 | 2 | 3 | 0 |
| [Gnosia](https://store.steampowered.com/app/1608290/) | 3 | 2 | 2 | 2 | 0 |
| [Raging Loop](https://store.steampowered.com/app/648100/) | 5 | 5 | 5 | 5 | 3 |
| [Ace Attorney](https://store.steampowered.com/app/787480/) | 4 | 3 | 3 | 4 | 0 |
| [Witch on the Holy Night](https://store.steampowered.com/app/2052410/) | 1 | 1 | 1 | 1 | 0 |
| [Higurashi Hou+](https://store.steampowered.com/app/2491040/) | 2 | 2 | 2 | 2 | 1 |
| [Kamaitachi no Yoru ×3](https://store.steampowered.com/app/2612660/) | 4 | 3 | 3 | 4 | 1 |
| [Urban Myth Dissolution Center](https://store.steampowered.com/app/2089600/) | 2 | 2 | 2 | 2 | 0 |
| [Natsuno Kanata beyond](https://store.steampowered.com/app/2597260/) | 3 | 3 | 3 | 3 | 0 |
| [Enjoy the Diner](https://store.steampowered.com/app/2336980/) | 5 | 2 | 2 | 5 | 0 |
| **Total** | **34** | **27** | **27** | **33** | **5** |

One visible Japanese passage was transcribed per frame before inference. A subsequent visual audit of [Ace Attorney frame 1](https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/787480/8dfc87eda3defa610a842b456dfacb0724c426d1/ss_8dfc87eda3defa610a842b456dfacb0724c426d1.1920x1080.jpg?t=1768866317) confirmed 見守る, initially mistranscribed as 見学する. This changed literal hits from 26 to 27 and lexical hits from 32 to 33. The engine and predictions stayed unchanged. Punctuation labels reflect visual transcription where exact Unicode cannot be inferred.

The four flags in the results follow the table order. All remove whitespace, including line breaks. Literal requires the entire passage as a contiguous substring, punctuation included. NFKC applies compatibility normalization first. The lexical diagnostic keeps only Unicode letters and numbers after NFKC. It is a passage hit rate, not character accuracy. Only target requires equality with the entire whitespace-stripped OCR output. Extra names, other valid dialogue and UI labels can prevent equality. In 22 of 27 literal hits there was other text. Empty controls use one flag for empty output. All 12 passed (5 Witch, 4 ATRI, 3 Gnosia).

Six misses involved punctuation alone, mostly ellipses, quotation marks and exclamation marks. In Gnosia frame 4, Nagato read the S of SQ as 8. A practical next test is separating active dialogue from other visible text for history while retaining full-screen lookup. This field test is separate from the 60-dialogue five-rendering stress score.

## Replay

From `src-tauri` on Linux after the normal frontend build:

```bash
cargo build --release --locked --features benchmarks --example suite
taskset -c 0,2,4,6 python3 -B benchmarks/real.py target/release/examples/suite /tmp/steam-results.json
```

Use a fresh output path. The script downloads the public Steam screenshots to a temporary directory. Pass `--images DIR` for offline use with matching files. Image hashes prevent silent replacements. Removed or changed CDN assets will stop a replay. The repository stores hashes and lengths of the three reference forms, not the images or dialogue. The script searches candidate spans of the recorded lengths and compares SHA-256 digests. Each image is counted once. Three separate processes must agree on every raw OCR output.

Intel Core i5-13420H on Linux, release CPU inference, excluding JPEG decode and four warm-ups per process. P50/P95/P99 over 102 dialogue samples were 257.26/452.35/629.24 ms. The 36 control samples measured 94.69/99.89/100.38 ms. Timings on a shared desktop vary. See the [synthetic benchmark](../benchmarks.md) for the separate regression protocol.
