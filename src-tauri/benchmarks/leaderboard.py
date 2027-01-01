"""Generate the offline exact-page OCR comparison from recorded predictions."""

import argparse
import json
from pathlib import Path

from compare import read_results
from score import aggregate

ROOT = Path(__file__).resolve().parent
DOCS = ROOT.parents[1] / "docs"
FAMILIES = ("Nagato", "Meiki", "PP-OCR", "Tesseract")


def family(name):
    for prefix in FAMILIES:
        if name.startswith(prefix):
            return prefix
    raise ValueError(f"Unknown OCR family: {name}")


def history(archive, full=None, reconstructed=None):
    pages = archive["pages"]
    total = sum(bool(p[2]) for p in pages)
    if len(pages) != 69 or total != 68:
        raise ValueError("Expected 68 text pages and a negative control")
    predictions = archive["predictions"].copy()
    if full:
        rows = [r for r in full["runs"][0] if r["metric"] == "legacy"]
        if [[r["id"], r["group"], r["want"]] for r in rows] != pages:
            raise ValueError("Historical page labels or order differ")
        predictions.setdefault("Nagato " + full["nagato"], [r["got"] for r in rows])
    sources = {}
    if reconstructed:
        if (
            not full
            or reconstructed["frames"] != full["frames"]
            or reconstructed["passes"] < 3
        ):
            raise ValueError("Incompatible reconstruction run")
        snapshots = reconstructed["snapshots"]
        if len(snapshots) != 5 or len({r["source"] for r in snapshots}) != 5:
            raise ValueError("Expected five distinct OCR snapshots")
        for index, snapshot in enumerate(snapshots, 1):
            name = f"Nagato R{index}"
            predictions[name] = snapshot["outputs"]
            sources[name] = snapshot["source"][:8]
    result = []
    for name, outputs in predictions.items():
        hits = sum(
            want == got
            for (_, _, want), got in zip(pages, outputs, strict=True)
            if want
        )
        result.append([name, hits, total, family(name), sources.get(name)])
    return sorted(result, key=lambda row: -row[1])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--full", type=Path, default=DOCS / "benchmarks/nagato-2.0-full.json.gz"
    )
    parser.add_argument("--out", type=Path, default=DOCS / "benchmark.html")
    args = parser.parse_args()
    full = read_results(args.full)
    baseline = read_results(DOCS / "benchmarks/engines-v2.json.gz")
    for key in ("suite", "frames", "fixtures", "corpus"):
        if baseline[key] != full[key]:
            raise ValueError(f"Incompatible {key} for historical comparison")
    if full["engine"] != "all" or len(full["runs"]) < 3:
        raise ValueError("Expected three or more complete runs")
    list(aggregate(full["runs"]))
    data = history(
        read_results(ROOT / "historical.json.gz"),
        full,
        read_results(ROOT / "reconstructed.json.gz"),
    )
    print(" | ".join(f"{name} {hits}/{total}" for name, hits, total, *_ in data))
    template = (ROOT / "chart.html").read_text(encoding="utf-8")
    args.out.write_text(
        template.replace("__DATA__", json.dumps(data).replace("<", r"\u003c")),
        encoding="utf-8",
    )


if __name__ == "__main__":
    main()
