# KonaBench 1.0 — Kotozumi release benchmarks

[Steam field test](benchmarks/steam.md) · 34 real Japanese passages from 11 titles and 12 empty controls, scored separately from synthetic stress.

The [Nagato 2.0 results](#nagato-20) use the [strict five-style test](#strict-evaluation-and-offline-chart). [Open the offline comparison](benchmark.html). KonaBench 1.0 names the existing tests and retains the v2 file format for direct replay.

The [current protocol](#engine-suite-v2) separates seven engines. The original v1 reference application is commit `c7654197bcfe11343dcd0572994b5d6e9a2f83ce` with the suite and its feature-gated OCR adapter added. The suite exercises the Rust library without launching a desktop, game or network service. All data is synthetic or bundled, and each pass uses a fresh temporary SQLite database.

## Reproduce

Install the usual Tauri build dependencies, Python 3, Pillow and Noto Sans/Serif CJK. From the repository root on Linux:

```bash
pnpm install --frozen-lockfile
pnpm build
cd src-tauri
python3 -B benchmarks/run.py /tmp/kotozumi-results.json
python3 -B benchmarks/run.py --report /tmp/kotozumi-results.json
python3 -B benchmarks/compare.py /tmp/before.json /tmp/after.json
```

Use a new output path for each run. The default command builds with `cargo build --release --locked --features benchmarks --example suite` and launches three independent processes. Pass `--font /path/to/NotoSansCJK-Regular.ttc` for another font location. Use `--binary` to run a previously built release example. The raw JSON records nanoseconds, predictions, references, results and SHA-256 fingerprints. The comparison script checks that the recorded answers repeat and the two inputs agree. Percentiles use nearest rank on pooled observations. A negative time delta indicates an improvement.

## Original workloads

- **Nagato 1.6** (`nagato-ocr-1.6`). CPU inference from decoded RGB images to the full-window dialogue string, including preprocessing, detection, recognition, any contextual correction and secondary checks. This excludes game capture, file I/O and rendering. Each process warms up on the first image of each style. The same 12 Japanese lines appear on a 1280×720 scene with clean, outlined/shadowed or ruby text and a 480×270 scene with 10–13 px text. Exact match compares the entire string. CER is the sum of Unicode scalar Levenshtein distances divided by total reference length. No punctuation or whitespace is stripped. These single-line cases do not measure vertical text, motion, or general game accuracy.
- **Tsukasa and Asakura**. [300 distinct attributed Japanese sentences](../src-tauri/benchmarks/README.md), 290 surface forms and 91 target lemmas. Each pass queries the final character of each target once through `lookup::at_cursor`, including segmentation, phrase search, SQLite, furigana and Haruhi ranking. Eight unrelated lookups warm the path. Top-1 requires the exact lemma. The stricter measure also requires the selected character span. The standalone rule test receives the annotated surface and checks whether any candidate contains the expected lemma after kana normalization. Its latency is the mean of 32 calls per target before taking percentiles. Candidate recall is not top-1 accuracy.
- **SQLite**. File-backed WAL, normal synchronous mode, 326,289 bundled dictionary entries, 60,000 synthetic Jiten rank rows, 50,000 known words evenly divided across five states and 50,000 saved lines. One warm-up followed by 30 measurements per operation per pass. The queries count live words by state, load the latest 200 lines across novels and compute unknown ranges on 423 characters from the first 24 sentences with warm morphology. The state query adds deterministic ordering to the Settings query.
- **Coverage proxy**. Production displays cached Jiten coverage. No external API round trip is timed. The local SQL workload joins 10,000 unique forms against the known vocabulary, treating young, mature and mastered as learned. Each form has 1–23 occurrences. The synthetic expected results are 5,000/10,000 types and 59,989/120,000 occurrences.

## Baseline before optimization

Measured 2026-12-31 on an Intel Core i5-13420H, CachyOS Linux 7.3.8 x86_64, Rust 1.101.0, Pillow 13.0.0. The suite processes were pinned to logical CPUs 0,2,4,6 with `taskset -c 0,2,4,6`. This was a shared desktop, not an isolated latency lab. The release profile uses size optimization and LTO. Setup, first model initialization and database seeding are excluded.

| Workload | Observations | P50 ms | P95 ms | P99 ms |
|---|---:|---:|---:|---:|
| Nagato, all | 144 | 172.296 | 217.618 | 246.290 |
| Clean | 36 | 174.605 | 232.577 | 298.589 |
| Outline and shadow | 36 | 174.322 | 212.792 | 217.618 |
| Furigana | 36 | 195.822 | 232.265 | 246.290 |
| Low resolution | 36 | 140.602 | 165.294 | 185.939 |
| Cursor lookup | 900 | 0.260297 | 1.430046 | 1.805576 |
| Deinflection only | 900 | 0.001608 | 0.004102 | 0.005368 |
| Coverage proxy | 90 | 6.947 | 9.347 | 13.156 |
| Counts by state | 90 | 82.834 | 101.241 | 124.280 |
| Recent history | 90 | 55.668 | 72.725 | 81.542 |
| Unknown ranges | 90 | 0.861 | 1.208 | 1.553 |

Per pass, all four styles scored 9/12 exact and 3/118 edits each. Overall CER was 12/472 (2.54%) with 36/48 exact (75%). All errors were ASCII substitutions for full-width exclamation or question marks. Cursor lookup returned the target lemma 256/300 times (85.33%) and the correct lemma plus exact span 244/300 times (81.33%). Rule recall was 300/300. Strict scoring treats alternative spellings such as する and 為る as different. This sample does not estimate accuracy across all fonts or novels.

### Where the dictionary misses

The largest strict top-1 gaps are する (0/20) and potential verbs (8/16). Of the 20 する examples, 14 returned the alternative spelling 為る. Some other targets return unrelated homophones such as 刷る or a suffix such as ない. Potential verbs can have their own entries, e.g. 読める instead of 読む. This explains why a rule engine that always proposes the target can still yield imperfect first results. The fixture deliberately scores these cases without rewriting expected answers.

### Replay and audit

From `src-tauri/`, the stored measurements can be inspected without a build:

```bash
python3 -B benchmarks/run.py --report ../docs/benchmarks/before.json.gz
python3 -B benchmarks/run.py --report ../docs/benchmarks/after.json.gz
python3 -B benchmarks/compare.py ../docs/benchmarks/{before,after}.json.gz
python3 -B -m unittest discover -s benchmarks
```

The original font SHA-256 was `b76b0433203017ca80401b2ee0dd69350349871c4b19d504c34dbdd80541690a`. The generated frame set had fingerprint `0fefb3e4733612c3a994456bc0a2c8b60ebdf30cdf97b8265ba443daa8bdb246`. Different Pillow, font or PNG encoder versions may change the fingerprint. The raw files also include the binary and corpus hashes. The comparator checks every OCR string, top lemma, matched surface, span correctness, rule hit, coverage tuple, state counts, history IDs and unknown ranges.

To measure the original production code with the new v2 harness, run these Bash commands from the repository root. They extract the release candidate into a temporary directory, then add only the instrumentation. Compare with another v2 run. The v1 archives above use fewer workloads and a different order. Build dependencies and the Cargo cache are required.

```bash
base=$(mktemp -d)
git archive c7654197bcfe11343dcd0572994b5d6e9a2f83ce | tar -x -C "$base"
cp -r dist "$base/"
cp -r src-tauri/benchmarks "$base/src-tauri/"
cp src-tauri/examples/suite.rs "$base/src-tauri/examples/"
sed -n '/^\[features\]/,$p' src-tauri/Cargo.toml >> "$base/src-tauri/Cargo.toml"
sed -n '/^\/\/\/ Run the production CPU recognizer/,$p' src-tauri/src/commands/ocr.rs >> "$base/src-tauri/src/commands/ocr.rs"
sed -n '/^\/\/\/ Replay a weak glyph/,$p' src-tauri/src/commands/ocr/screen/nagato_ocr.rs >> "$base/src-tauri/src/commands/ocr/screen/nagato_ocr.rs"
sed -n '/^#\[cfg(feature = "benchmarks")\]/,$p' src-tauri/src/lib.rs >> "$base/src-tauri/src/lib.rs"
(cd "$base/src-tauri" && cargo build --release --locked --features benchmarks --example suite)
taskset -c 0,2,4,6 python3 -B src-tauri/benchmarks/run.py --binary "$base/src-tauri/target/release/examples/suite" "$base/before.json"
```

Adjust the CPU list on other hardware and use the same affinity for both measurements. Run the two binaries separately, after compilation finishes. Check that answers agree before interpreting speed differences.

## Optimization experiments

- **SQLite**. The original plans sorted the live vocabulary by state and scanned the full history. A pilot index on `(deleted_at, state)` made the coverage join prefer a state scan over the primary key. A partial index on live states still took 57.77 ms at P50 on this build. Migration 0005 replaces the deletion index with `(deleted_at, state, source)` so the aggregate uses a covering index while the coverage join retains the primary key. A separate timestamp index serves the unfiltered history query, including row ID tie-breaking. On an upgrade simulation with SQLite 3.55.0 the two changes added 1,933,312 bytes of occupied pages (about 1.84 MiB). Index construction is a one-time upgrade cost. Timings below are for reads, not write throughput.
- **Dictionary**. Once Asakura supplies the complete surface, lemma or expression, Tsukasa can skip shorter prefixes that were discarded after decoding. The unrestricted lookup and fallback still search all prefixes. The deinflector checks its bounded candidate list for duplicates without a separate string-copying hash set. This trades hashing for a linear scan on short lists. The rule-only measurement includes that change, and cursor lookup measures the combined path.
- **OCR**. Compiling only the image dependency at optimization level 3 produced P50/P95 of 176.08/208.09 ms, a slower median despite a lower tail. This profile override was discarded.

The retained Nagato change computes the same triangle weights for the detector, streams one RGB scanline at a time and writes directly to the padded BGR tensor. It removes the full input clone and full intermediate image for this path. A regression test checks every normalized channel and padding value against the original image filter on six shapes, including 1280×720. The ONNX weights, thresholds, fallback models and version are unchanged.

## Final release build

| Workload | P50 ms | P95 ms | P99 ms | P50 change vs initial |
|---|---:|---:|---:|---:|
| Nagato, all | 116.865 | 165.529 | 192.608 | −32.2% |
| Clean | 112.353 | 171.571 | 179.446 | −35.7% |
| Outline and shadow | 111.174 | 161.252 | 177.270 | −36.2% |
| Furigana | 129.068 | 192.608 | 212.714 | −34.1% |
| Low resolution | 108.521 | 165.529 | 174.441 | −22.8% |
| Cursor lookup | 0.194594 | 0.589513 | 0.834173 | −25.2% |
| Deinflection only | 0.001080 | 0.002743 | 0.003785 | −32.8% |
| Coverage proxy | 6.444 | 7.520 | 8.120 | −7.2% |
| Counts by state | 3.588 | 3.941 | 4.079 | −95.7% |
| Recent history | 1.381 | 1.666 | 1.914 | −97.5% |
| Unknown ranges | 0.596 | 0.768 | 1.199 | −30.8% |

All recorded answers matched across the original and final runs, including the OCR punctuation errors. Low-resolution OCR P95 changed from 165.294 to 165.529 ms (+0.1%). The older, separate Nagato benchmark also retained 395/400 exact lines. Its cases and scoring differ from the single-frame suite above.

## Repeat with the original binary as a control

The initial baseline and optimized run were hours apart. To check for desktop load effects, I ran the original binary again, followed by the optimized binary with the same affinity and three passes each. All four runs agree on recorded answers. The original OCR median alone varied from 172.296 to 136.462 ms, so the consecutive pair below is the preferred estimate of speedup. Comparing the first optimized P95 (165.529 ms) against the later original (157.377 ms) would even change the sign of the difference.

| Workload | P50 before → after, ms | P95 before → after, ms | P99 before → after, ms |
|---|---:|---:|---:|
| Nagato | 136.462 → 111.455 | 157.377 → 135.087 | 166.447 → 144.265 |
| Cursor lookup | 0.233096 → 0.191205 | 1.204757 → 0.567033 | 1.637143 → 0.797047 |
| Deinflection | 0.001415 → 0.001053 | 0.003482 → 0.002665 | 0.004627 → 0.003604 |
| Coverage proxy | 5.931 → 5.756 | 6.822 → 6.406 | 7.272 → 7.058 |
| Counts by state | 65.165 → 3.447 | 78.283 → 3.736 | 84.119 → 3.990 |
| Recent history | 45.421 → 1.406 | 51.489 → 1.596 | 58.272 → 1.778 |
| Unknown ranges | 0.728 → 0.589 | 0.877 → 0.716 | 1.240 → 0.965 |

Low-resolution OCR had a smaller median gain (3.8%) and a higher P95 (118.344 → 122.050 ms, +3.1%). The 36 samples per style limit tail precision. The coverage query and unknown-range algorithm were unchanged. Treat those timings as observations only, especially the small coverage difference.

Replay the consecutive pair from the repository root with `python3 -B src-tauri/benchmarks/compare.py docs/benchmarks/{control,repeat}.json.gz`.

## Engine suite v2

Use the [runner guide](../src-tauri/benchmarks/README.md) for individual invocations. The [raw baseline](benchmarks/engines-v2.json.gz) was produced with the following command from `src-tauri` after building the release example.

```bash
taskset -c 0,2,4,6 python3 -B benchmarks/run.py --binary target/release/examples/suite /tmp/k2full.json.gz
python3 -B benchmarks/run.py --report --details /tmp/k2full.json.gz
python3 -B benchmarks/run.py --report --misses /tmp/k2full.json.gz
```

Each score is a percentage for one task. The scores have different denominators and are not averaged across engines. Percentiles cover individual measured calls unless the row names a batch. Setup, disk image decoding and model warm-up are excluded. Three processes provide repeated timings. The scorer rejects different answers across processes and counts each quality case once.

### What each score means

- **Nagato 1.6** (`nagato-ocr-1.6`). The primary measure is exact page accuracy on 100 new three-line pages, using the 300 attributed sentences in seeded order across five styles. It counts line breaks, punctuation, substitutions and extra output. The secondary line score compares lines in order. The 48 single-line tests keep their strict v1 protocol. The 400-line historical set and 144-line challenge use their original NFKC normalization, whitespace removal, line membership and ordered character distance. The challenge includes known regression cases. Report the blank page separately. These are static synthetic pages. No result here measures tracking during animation or real game capture.
- **Miyuki** (`miyuki-context`). Replay 32 simulated OCR candidate lists horizontally and vertically. Each includes one competing glyph at confidence 0.34. The observed glyph has confidence 0.48 or 0.95. Score the mean of exact repair on corrupt input and exact preservation on correct input. This prevents a no-op from earning full credit. Both directions use the same texts. Timing includes candidate construction and string reconstruction. This tests correction given an alternative, independent of the probability of the recognizer generating that alternative.
- **Asakura** (`asakura-seg`). Uncached Sudachi tokenization must recover the exact lemma and both scalar offsets at the last character of the annotated surface. Report boundary accuracy and standalone deinflection recall separately. Recall allows any candidate, including the unmodified input.
- **Tsukasa** (`tsukasa-dict`). Given each gold lemma, score the first returned spelling from the production dictionary search. Also report whether the expected entry with a definition appears anywhere. Repeated lemmas reflect the original 300 targets. Independently check full furigana alignment on 24 cases, including plain kana, grouped kanji and mixed okurigana. Ruby time averages 64 calls per case.
- **Haruhi 1.0** (`haruhi-intelligence-1.0`). Given the headword and its dictionary candidates, score the top reading and an English gloss fragment on 32 cued contexts before and after ranking. Time only ranking and the optional noun hint. Eight neutral controls must preserve the entire selection. A separate end-to-end study report uses 300 alternating lines and checks name counts and suggested vocabulary before queueing, after queueing and after learning or ignoring words. Ten repetitions per state estimate latency. These small targeted tests overlap current rules and are not an independent estimate of general semantic understanding.
- **Kyon** (`kyon-telemetry`). Each of 120 traces contains 1,000 timestamped events. Four AFK limits, repeated timestamps, gaps at and around the limit, long pauses, retries, wrong-session deletions and valid removals exercise the state machine. All counters, rates and transition checks must agree with expected values throughout the trace. Time includes the checks. Rates have an absolute tolerance of 1e−7.
- **Kagami** (`kagami-sync`). Merge synthetic snapshots with a union of 100, 10,000 or 50,000 words and one session per ten words. Each size covers both device orders and re-merging the merged result, repeated four times. Check every word, session, novel and preference against the constructed expected state, including tombstones and later edits. An idempotent merge must not require a push. Validation is outside the timer. This is local reconciliation only. Transport, authentication and disk persistence are separate concerns.

### Regression policy

The Linux CI job checks the benchmark build with strict Clippy and tests the scoring code without running a long CPU comparison on shared runners. For release evaluation, compare identical fixture hashes and engine selections with `check.py`. It rejects any drop in measured quality, including subgroups, and can enforce an explicit P95 budget. Use `compare.py` for performance-only changes where all recorded outputs must stay identical. Review individual misses even when aggregate quality holds. Small groups and P99 with fewer than 100 samples are especially sensitive to outliers.

### Measured results, 2026-12-31

Same Linux host and CPU affinity as v1. Each pass processed 241 OCR frames containing 892 reference lines. Each row uses a different task. The latency units for Kyon are milliseconds per 1,000 events and for Kagami milliseconds per 50,000-word merge.

| Engine | Primary score / 100 | Evidence | P50 ms | P95 ms | P99 ms |
|---|---:|---|---:|---:|---:|
| Nagato 1.6 | 51.00 | 51/100 strict pages | 169.864 | 214.689 | 243.556 |
| Miyuki | 95.00 | 36/40 repaired, 24/24 preserved | 0.001043 | 0.036495 | 0.051689 |
| Asakura | 84.67 | 254/300 lemma and boundaries | 0.049582 | 0.102955 | 0.134879 |
| Tsukasa | 93.33 | 280/300 exact top spellings | 0.074735 | 0.287220 | 0.373041 |
| Haruhi 1.0 | 93.75 | 30/32 cued contexts | 0.001917 | 0.007204 | 0.080875 |
| Kyon | 100 | 120/120 traces | 0.050632 | 0.066841 | 0.074353 |
| Kagami | 100 | 9/9 merge scenarios across all sizes | 48.320 | 67.436 | 68.519 |

**Nagato.** The new strict corpus produced 68 edits in 5,561 characters (1.22% CER) and 238/300 exact lines. Unicode NFKC alone, keeping whitespace and order, raised agreement to 94/100 pages and 292/300 lines. Width differences such as ？ vs ? explain many misses. The same predictions are scored twice. No normalization is applied to production text. The original single-line suite retained 36/48 exact (2.54% CER), the historical set 395/400 (0.15% CER) and the challenge 133/144 (0.78% CER). The blank page stayed empty. Do not compare these percentages as a time series.

**Language.** Miyuki left 暗合 and 入ロ unchanged when the expected spellings were 暗号 and 入口, on both axes. Asakura got 270/300 boundaries and 300/300 rule candidates. Potential forms matched 16/16 boundaries but only 1/16 strict lemmas. All 20 Tsukasa misses targeted する. A different dictionary spelling still fails the exact test. Furigana passed 24/24. With context Haruhi raised cued accuracy from 7/32 to 30/32, preserved 8/8 neutral cases and passed all three study states (5.471 ms median per report). It did not select あく for 店のシャッターが開く or 扉がゆっくり開く. The complete cursor path yielded 256/300 lemmas and 244/300 exact spans with the right lemma (0.210/0.646/0.915 ms P50/P95/P99).

**State.** Kyon passed 120,000 event checks per pass. Kagami P50 rose from 0.064 ms for 100 words to 7.807 ms for 10,000 and 48.320 ms for 50,000. Passing these deterministic contracts does not imply fault-free sync or accurate human reading-time estimates in every environment.

## Strict evaluation and offline chart

[Interactive report](benchmark.html) · [Archived historical predictions](../src-tauri/benchmarks/historical.json.gz) · [Paired stress run](benchmarks/stress-v1.json.gz)

The offline chart compares 14 OCR runs on the same 68 text pages (400 lines). Each page must match exactly, including punctuation, whitespace and line order. The blank control is excluded. Use the model count menu to search by name or source hash, toggle families or individual entries and filter the table and chart together. See [model origins and rendering protocol](OCR_BENCHMARK.md).

Solid teal bars identify Nagato releases and reconstructed snapshots. Checkerboards group the other pipelines by their underlying OCR family, including Meiki + Miyuki, which uses Kotozumi's own contextual correction. Each family keeps the same color across variants.

**Version history.** The earliest recorded engine version is 1.6. The archived Meiki runs predate the Nagato version labels. We rebuilt five earlier `meiki.rs` snapshots from local Git checkpoints. R1–R5 are chart labels only. No verified mapping links these snapshots to Nagato 1.0–1.5. Application tags do not identify OCR versions.

Each snapshot ran three times on the same CPU fixtures with the same rendered frame digest. All three passes agreed on every page within each snapshot. The [prediction archive](../src-tauri/benchmarks/reconstructed.json.gz) includes full commit and source blob IDs. See the [replay instructions](../src-tauri/benchmarks/README.md#replaying-early-ocr-revisions) for dependencies and checkpoint availability.

| OCR pipeline | Exact pages / 68 |
|---|---:|
| Nagato 2.0 | 63 |
| PP-OCRv6 small | 44 |
| PP-OCRv4 JP | 19 |
| Nagato 1.6 | 18 |
| Meiki + Miyuki | 18 |
| Nagato R5 · `c4c763c8` · PP-OCR verification and context | 18 |
| Meiki optimized | 17 |
| Nagato R4 · `2f467501` · contrast and vertical text | 17 |
| Nagato R1 · `d7aa93a2` · early Meiki detector | 15 |
| Nagato R2 · `01f38390` · ellipses and confidence | 15 |
| Nagato R3 · `dcce8240` · bounds and character corrections | 8 |
| Meiki initial | 8 |
| Tesseract Fast | 5 |
| Tesseract Best | 4 |

The 14 entries include overlapping implementations. R3 reproduced Meiki initial, R4 reproduced Meiki optimized and R5 reproduced Nagato 1.6 on all 69 frames. R1 and R2 tied on exact pages but differed on 11 transcriptions. Every reconstructed pipeline returned empty text for the blank control.

**Stress v1.** Sixty additional original Japanese lines appear in five paired 960×540 scenes. These include short responses, choices, numbers, confusable characters and complex kanji. For each line the output must match every Unicode scalar in all five renderings. No trimming, punctuation folding, partial credit or best-of-five selection is allowed. A separate NFKC diagnostic isolates compatibility differences. Five empty scenes check hallucinations. No new weights were used. This small public regression set is not a hidden sample of real games.

For Nagato 1.6 on the same pinned CPU and release binary, 33/60 dialogues passed all five conditions (55%), rising to 42/60 after NFKC (70%). Individual exact scores were 43/60 outlined with noise, 37/60 at 11 px, 44/60 with glow, 46/60 in low-contrast serif near the edge and 44/60 in oblique text. Across the 300 nonblank scenes, 214 were exact with 117 edits over 3,240 reference characters (3.61% CER). All five controls stayed empty. Three runs produced identical predictions. P50/P95/P99 across 915 inferences including controls were 106.56/128.86/142.46 ms. At 11 px errors included 約束 → 束 and 齧る → 留る.

From `src-tauri` after the standard release build, use fresh filenames for both runs.

```bash
python3 -B benchmarks/run.py --engine stress --details /tmp/stress.json.gz
python3 -B benchmarks/run.py --report --misses /tmp/stress.json.gz
python3 -B benchmarks/check.py --strict --target 90 ../docs/benchmarks/stress-v1.json.gz /tmp/stress.json.gz
python3 -B benchmarks/check.py --strict ../docs/benchmarks/engines-v2.json.gz /tmp/full.json.gz
python3 -B benchmarks/leaderboard.py --full /tmp/full.json.gz --out /tmp/report.html
```

Use `python3 -B benchmarks/leaderboard.py` to rebuild the checked-in HTML from the saved archives. The eight archived pipelines stay frozen. The report adds the selected engine to the exact-page chart after checking the frame hashes, page labels and order. The five-style stress test runs separately in the CLI. The optional `--target 90` gate requires at least 54 of 60 distinct dialogues and all five blank controls in every pass. It applies independently of per-case regression checks. The strict gate requires at least three runs per archive and rejects losses per recorded criterion on each case, including a new error offset by a win elsewhere. SQL outputs must remain identical. Latency enforcement stays opt-in with `--p95-percent` on comparable hosts. A passing gate means no measured loss against the chosen reference, not perfect accuracy.

## Nagato 2.0

**KonaBench 1.0 target: 90/100.** Nagato 2.0 (`nagato-ocr-2.0`) scored **95/100** on the paired stress task. It read 57 of 60 dialogues exactly in all five renderings, up from 33 with Nagato 1.6. Each pass scored the same 60 dialogues. Repetitions measure timing and determinism, not extra test cases.

| Stress metric | Nagato 1.6 | Nagato 2.0 |
|---|---:|---:|
| All five exact | 33/60 | 57/60 |
| All five after NFKC (diagnostic only) | 42/60 | 57/60 |
| Outline | 43/60 | 58/60 |
| Micro (11 px) | 37/60 | 59/60 |
| Glow | 44/60 | 60/60 |
| Serif | 46/60 | 60/60 |
| Tilt | 44/60 | 60/60 |
| Exact frames | 214/300 | 297/300 |
| Character errors | 117/3,240 (3.61%) | 3/3,240 (0.09%) |
| Clean negative controls | 5/5 | 5/5 |
| P50 / P95 / P99, ms | 106.56 / 128.86 / 142.46 | 92.67 / 117.39 / 121.83 |

[Stress predictions](benchmarks/nagato-2.0-stress.json.gz) · [Full suite](benchmarks/nagato-2.0-full.json.gz) · [Engine changes](OCR_BENCHMARK.md#nagato-20)

The remaining errors are a final ！ read as 」 at 11 px, ふたつ read as ふたっ and a missing leading … in ……君も？ with outline. No text was emitted for the five empty scenes. The reference strings, rendering code and scoring logic are unchanged from `7f4da6d`. Both stress archives pass fixture identity checks. **These are development-set results.** We inspected failed images while tuning the verifier. The score cannot be interpreted as the probability of a correct reading in an unseen game.

Measurements used three processes per workload and the same release binary for both Nagato 2.0 workloads, pinned to CPUs 0,2,4,6. Timings include all controls. Selective verification can consume more CPU, especially on tiny text. The final 2027-01-01 run is faster than the archived 1.6 run, but CPU load was not isolated. An earlier 2.0 candidate with identical stress predictions measured 159.09 and 113.97 ms median in two runs of the same binary. Do not attribute the observed timing difference to the engine alone.

### Broader checks

| Workload | Nagato 1.6 | Nagato 2.0 |
|---|---:|---:|
| Single-line exact | 36/48 | 48/48 |
| Historical literal pages | 18/68 | 63/68 |
| Historical NFKC pages | 65/68 | 65/68 |
| Historical literal lines by position | 270/400 | 388/400 |
| Challenge lines, legacy normalization | 133/144 | 135/144 |
| Three-line corpus, exact pages | 51/100 | 92/100 |
| Three-line corpus, NFKC pages | 94/100 | 95/100 |
| Three-line corpus, CER | 1.22% | 0.20% |
| Three-line corpus, P50 / P95 / P99, ms | 169.86 / 214.69 / 243.56 | 141.06 / 216.39 / 260.33 |

Most of the historical literal improvement is typography. The number of NFKC-exact historical pages stayed flat. Longer pages can take more time at the tail. The first candidate lost individual characters in four additional scenes. We reserved verification slots for weak kanji and protected narrow digits surrounded by whitespace, then reran both suites. The final archives passed both strict quality checks against 1.6. The three-line corpus and challenge cases were also inspected during development. Separate local tests used four user-provided screenshots for text and selected cursor positions. Those screenshots are not distributed.
