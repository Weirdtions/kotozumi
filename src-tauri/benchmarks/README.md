# KonaBench 1.0 — Suite fixtures

Run the suite as described in [the benchmark report](../../docs/benchmarks.md). Do not use a personal profile.

## Japanese sentences

The Japanese sentence column in [japanese.tsv](japanese.tsv) is reproduced from the [Tatoeba Japanese detailed export](https://downloads.tatoeba.org/exports/per_language/jpn/jpn_sentences_detailed.tsv.bz2) dated 2026-12-26. The compressed source SHA-256 was `0311de1f82865fc26616bc440c66e2a186f012491eb5eafc6e70ee004b5f5986`. The export changes, so the suite ships a fixed subset. The original sentences belong to the contributors credited on each row and are available under [CC BY 2.0 FR](https://creativecommons.org/licenses/by/2.0/fr/). See [Tatoeba attribution guidance](https://tatoeba.org/en/terms_of_use). To open the source of any row, append its first field to `https://tatoeba.org/en/sentences/show/`.

UTF-8, tab-separated, without a header. Columns are sentence ID, author, unchanged Japanese text, zero-based Unicode scalar offset, target surface, expected dictionary form and construction group. The last four columns are Kotozumi annotations. Targets were selected by matching inflections of a manually specified verb and adjective list against real sentences, varying forms within each group and reviewing ambiguous and compound forms. They were fixed before measuring the lookup engine. For verbal nouns the target is the inflection of する. These are task-specific labels, not an independently adjudicated linguistic corpus. Some verbs have alternative possible lemmas, especially potentials. A longer valid idiom can also miss the strict target.

## Other inputs

- `screens.py` renders 12 original Japanese dialogues in four styles. Each has a single reference string. The furigana is auxiliary text, so returning it as dialogue counts as an error.
- `seed.sql` uses the bundled dictionary to generate test-only frequency ranks and vocabulary states. No Jiten account, live deck or API key is used.
- `coverage.sql` estimates type and occurrence-weighted coverage locally for the fixture. Production library coverage comes from Jiten.

## Engine suite v2

Run from `src-tauri` with the usual Rust/Tauri build environment, the built frontend, Python 3 and Pillow. The full OCR suite uses Noto Sans CJK Regular/Bold and Noto Serif CJK Regular discoverable by filename. For other engines no fonts are needed.

```bash
python3 -B benchmarks/run.py /tmp/full.json.gz
python3 -B benchmarks/run.py --engine haruhi --details /tmp/haruhi.json.gz
python3 -B benchmarks/run.py --report --details ../docs/benchmarks/engines-v2.json.gz
python3 -B benchmarks/check.py ../docs/benchmarks/engines-v2.json.gz /tmp/full.json.gz
python3 -B benchmarks/compare.py ../docs/benchmarks/engines-v2.json.gz /tmp/full.json.gz
python3 -B -m unittest discover -s benchmarks
```

- Choose `all` (default), `nagato`, `miyuki`, `asakura`, `tsukasa`, `haruhi`, `kyon`, `kagami` or `integration`. Each engine runs without other benchmark workloads. It still uses its normal production dependencies. The integration group measures lookup at the cursor and SQLite. The runner never opens the personal database.
- The default is three processes. Use `--runs 1` for smoke tests. For comparative work keep CPU affinity, fonts and host load consistent. Only use `--binary` with a v2 executable built from the current fixture sources. The runner fingerprints local assets and the supplied executable separately.
- `check.py` checks quality per workload and per group. To flag slowdowns on the same machine, append e.g. `--p95-percent 20`. A failure is a prompt to rerun under controlled conditions. `compare.py` is stricter about answers and rejects any output change, including improvements. For quality only, a single engine can also be checked against a full v2 baseline. Latency checks require matching modes and unchanged fixtures.
- `correction.tsv` gives category, observed text, first ambiguous character, competing glyph and expected output. `senses.tsv` gives left context, fixed headword, expected reading and an English gloss fragment. A dash requests an unchanged ordering with no contextual cue. `ruby.tsv` gives the expression, reading and expected base/reading pairs. These are hand-authored diagnostic fixtures. Do not edit labels to accommodate a model output.
- `--report --engine miyuki --misses` filters a saved full report and prints individual misses as JSON lines. Use any engine name.
- `--details` splits by style, conjugation or scenario. Raw results retain misses. A repeat with a different prediction fails the report. Quality is counted once per fixture regardless of process count. The latency sample count includes repeats.

## Strict mode

KonaBench 1.0 retains the suite v2 archive schema and the original stress fixtures. To enforce the Nagato target on every run and check individual regressions, run the following commands from `src-tauri`.

```bash
python3 -B benchmarks/run.py --engine stress /tmp/stress.json.gz
python3 -B benchmarks/check.py --strict --target 90 ../docs/benchmarks/stress-v1.json.gz /tmp/stress.json.gz
```

Use [the strict evaluation protocol](../../docs/benchmarks.md#strict-evaluation-and-offline-chart) to run the separate paired OCR stress test, check individual regressions with `--strict` and generate the offline chart. The original `all` mode stays compatible with suite v2. Run `--engine stress` separately with the same binary. The 60 additional dialogues in `dialogue.txt` are original fixtures. Historical OCR outputs are archived in `historical.json.gz` and are never substituted for fresh inferences.

### Replaying early OCR revisions

From `src-tauri`, run `python3 -B benchmarks/leaderboard.py` to regenerate the offline chart from archived predictions, including [the five reconstructions](reconstructed.json.gz). This needs no historical Git objects or OCR inference.

To repeat inference, the five local Git checkpoints listed in [reconstruct.py](reconstruct.py) must still be available. A fresh clone may lack these objects. Use the benchmark fonts and renderer, Rust release toolchain and bundled model assets. Run the following from `src-tauri` with a fresh destination.

```bash
python3 -B benchmarks/reconstruct.py "$(mktemp -d)" /tmp/reconstructed.json.gz
```

The harness builds isolated copies of the historical OCR paths with current dependencies. It checks model assets, rendered frame digest and page order before running three processes per snapshot. It saves one copy of the predictions only when all three agree. Compare the decompressed JSON with the archive. R1–R5 identify code snapshots, not upstream weight versions or official Nagato releases.
