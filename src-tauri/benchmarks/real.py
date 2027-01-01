"""Replay KonaBench's real screenshots without redistributing art or dialogue."""

import argparse
import hashlib
import json
import subprocess
import tempfile
import unicodedata
import urllib.request
from collections import defaultdict
from pathlib import Path

from compare import percentiles

MANIFEST = Path(__file__).with_name("steam.json")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def matches(text, targets):
    literal = "".join(text.split())
    normalized = "".join(unicodedata.normalize("NFKC", text).split())
    lexical = "".join(c for c in normalized if unicodedata.category(c)[0] in "LN")
    return [
        any(
            digest(value[i : i + length].encode()) == expected
            for i in range(len(value) - length + 1)
        )
        for value, (length, expected) in zip(
            (literal, normalized, lexical), targets, strict=True
        )
    ]


def report(cases, runs, binary):
    rows = []
    groups = defaultdict(list)
    for case, *samples in zip(cases, *runs, strict=True):
        if any(
            sample["id"] != case["file"] or sample["got"] != samples[0]["got"]
            for sample in samples
        ):
            raise ValueError(
                f"Unexpected order or nonrepeatable output: {case['file']}"
            )
        text = samples[0]["got"]
        key = case["title"] if case["targets"] else "Controls"
        hits = matches(text, case["targets"]) if case["targets"] else [not text.strip()]
        if case["targets"]:
            hits.append(digest("".join(text.split()).encode()) == case["targets"][0][1])
        row = {
            "file": case["file"],
            "hits": hits,
            "ns": [sample["ns"] for sample in samples],
            "output_sha256": digest(text.encode()),
        }
        rows.append(row)
        groups[key].append(row)
        if case["targets"]:
            groups["All dialogue"].append(row)
    print(
        "Game | frames | [literal, NFKC, lexical, only] or [empty] | ms [P50, P95, P99]"
    )
    for name, items in groups.items():
        print(
            name,
            len(items),
            [sum(values) for values in zip(*(r["hits"] for r in items), strict=True)],
            [round(t, 2) for t in percentiles([t for r in items for t in r["ns"]])],
        )
    return {
        "benchmark": "KonaBench 1.0 / Steam",
        "binary": digest(binary.read_bytes()),
        "manifest": digest(MANIFEST.read_bytes()),
        "rows": rows,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument(
        "--images",
        type=Path,
        help="Read original JPEGs locally instead of fetching from Steam",
    )
    args = parser.parse_args()
    cases = json.loads(MANIFEST.read_bytes())
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        frames = []
        for case in cases:
            name = case["file"]
            if name != Path(name).name or not case["url"].startswith(
                "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/"
            ):
                raise ValueError(name)
            if args.images:
                data = (args.images / name).read_bytes()
            else:
                with urllib.request.urlopen(case["url"], timeout=30) as response:
                    data = response.read()
            if digest(data) != case["sha256"]:
                raise ValueError(f"Screenshot changed: {name}")
            (root / name).write_bytes(data)
            frames.append([name, case["title"], ""])
        (root / "frames.json").write_text(json.dumps(frames))
        runs = [
            json.loads(subprocess.check_output([args.binary.resolve(), root, "nagato"]))
            for _ in range(3)
        ]
        result = report(cases, runs, args.binary)
        with args.output.open("x") as out:
            json.dump(result, out, indent=2)
            out.write("\n")


if __name__ == "__main__":
    main()
