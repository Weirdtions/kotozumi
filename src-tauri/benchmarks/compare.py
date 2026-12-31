"""Compare two suite outputs and reject any silent result changes."""

import gzip
import json
import sys
from collections import defaultdict
from math import ceil
from pathlib import Path


def read_results(path):
    path = Path(path)
    raw = path.read_bytes()
    return json.loads(gzip.decompress(raw) if path.suffix == ".gz" else raw)


def load(path):
    doc = read_results(path)
    timings = defaultdict(list)
    outputs = []
    for run in doc["runs"]:
        result = []
        for r in run:
            ns = r.pop("ns")
            timings[r["metric"]].append(ns)
            if r["metric"] == "ocr":
                timings[r["group"]].append(ns)
            result.append(r)
        if outputs and result != outputs:
            raise ValueError(f"Non-repeatable answers in {path}")
        outputs = result
    return (
        doc.get("suite", 1),
        doc.get("fixtures"),
        doc["frames"],
        doc["corpus"],
        outputs,
        timings,
    )


def percentiles(samples):
    ordered = sorted(samples)
    return [ordered[ceil(len(ordered) * p / 100) - 1] / 1e6 for p in (50, 95, 99)]


if __name__ == "__main__":
    _, before, after = sys.argv
    *inputs, a = load(before)
    *other, b = load(after)
    if inputs != other:
        sys.exit(
            "Different fixtures or answers. Review raw JSON before comparing timings."
        )
    print("Identical fixtures and recorded answers. Times in ms.")
    for key in a:
        pairs = zip(percentiles(a[key]), percentiles(b[key]))
        print(
            f"{key:<10}",
            "  ".join(f"{x:.6f} → {y:.6f} ({(y / x - 1):+.1%})" for x, y in pairs),
        )
