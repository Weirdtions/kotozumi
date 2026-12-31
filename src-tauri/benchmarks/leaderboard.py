"""Generate an offline, self-contained report from recorded predictions."""

import argparse
import json
import unicodedata
from collections import defaultdict
from pathlib import Path

from compare import read_results
from score import STYLES, aggregate, stress_groups

ROOT = Path(__file__).resolve().parent
DOCS = ROOT.parents[1] / "docs"
LABELS = [
    "Meiki inicial",
    "Meiki optimizado",
    "Meiki + Miyuki",
    "Nagato 1.6",
    "PP-OCRv4 JP",
    "PP-OCRv6 small",
    "Tesseract Fast",
    "Tesseract Best",
]
COLORS = [
    "#817c92",
    "#6876b2",
    "#8870ce",
    "#d6791b",
    "#00869c",
    "#1378cf",
    "#585a62",
    "#333743",
]


def nfkc(s):
    return unicodedata.normalize("NFKC", s)


def item(name, hits, color, unit):
    return [name, sum(hits), len(hits), color, unit]


def history(archive):
    pages = archive["pages"]
    if len(pages) != 69 or sum(bool(p[2]) for p in pages) != 68:
        raise ValueError("Expected 68 text pages and a negative control")
    result = [[], [], []]
    names = [
        "Meiki initial",
        "Meiki optimized",
        "Meiki + Miyuki",
        "Nagato 1.6",
        "PP-OCRv4 JP",
        "PP-OCRv6 small",
        "Tesseract Fast",
        "Tesseract Best",
    ]
    for key, name, color in zip(names, LABELS, COLORS, strict=True):
        pairs = [
            (p[2], g)
            for p, g in zip(pages, archive["predictions"][key], strict=True)
            if p[2]
        ]
        literal = [a == b for a, b in pairs]
        normalized = [nfkc(a) == nfkc(b) for a, b in pairs]
        lines = [
            j < len(b.splitlines()) and line == b.splitlines()[j]
            for a, b in pairs
            for j, line in enumerate(a.splitlines())
        ]
        for i, hits in enumerate([literal, normalized, lines]):
            result[i].append(item(name, hits, color, "líneas" if i == 2 else "páginas"))
    return result


def results(full, stress):
    for key in ("binary", "corpus", "nagato"):
        if full[key] != stress[key]:
            raise ValueError(f"Different {key} in full and stress runs")
    for doc, engine in [(full, "all"), (stress, "stress")]:
        if doc["engine"] != engine or len(doc["runs"]) < 3:
            raise ValueError("Expected three or more complete runs")
        list(aggregate(doc["runs"]))
    groups = stress_groups(stress["runs"][0])
    tests = [v for v in groups.values() if v["outline"]["want"]]
    if (
        len(tests) != 60
        or len(groups) != 61
        or len({v["outline"]["want"] for v in tests}) != 60
    ):
        raise ValueError("Wrong stress fixtures")
    by = defaultdict(list)
    for r in full["runs"][0]:
        by[r["metric"]].append(r)

    def ok(r):
        return r["got"] == r["want"]

    def paired(metric, condition):
        cases = defaultdict(list)
        for r in by[metric]:
            cases[r["id"]].append(condition(r))
        if any(len(v) != 2 for v in cases.values()) or {
            (r["id"], r["vertical"]) for r in by[metric]
        } != {(k, axis) for k in cases for axis in (True, False)}:
            raise ValueError("Missing correction orientation")
        return [all(v) for v in cases.values()]

    def merged(metric):
        if sorted(r["id"] for r in by[metric]) != list(range(12)):
            raise ValueError("Missing merge repetitions")
        return [all(r["hit"] for r in by[metric] if r["id"] % 3 == i) for i in range(3)]

    tests_ok = [all(map(ok, v.values())) for v in tests]
    rules = {r["id"]: r["hit"] for r in by["rules"]}
    engines = [
        item(
            "Nagato " + full["nagato"],
            tests_ok,
            COLORS[3],
            "diálogos exactos en 5 estilos",
        ),
        item(
            "Miyuki", paired("correction", ok), COLORS[2], "casos exactos en ambos ejes"
        ),
        item(
            "Asakura",
            [ok(r) and rules[r["id"]] for r in by["segment"]],
            COLORS[5],
            "lemas, límites y candidato",
        ),
        item(
            "Tsukasa",
            [ok(r) and r["hit"] for r in by["dictionary"]]
            + list(map(ok, by["ruby_split"])),
            COLORS[4],
            "búsquedas y alineaciones",
        ),
        item(
            "Haruhi 1.0",
            [r["hit"] for r in by["sense"] if r["group"] == "cue"],
            COLORS[1],
            "sentidos en contexto",
        ),
        item(
            "Kyon", [r["hit"] for r in by["telemetry"]], "#468254", "trazas completas"
        ),
        item(
            "Kagami",
            [x for size in (100, 10000, 50000) for x in merged(f"merge_{size}")],
            "#ab5461",
            "escenarios de fusión",
        ),
    ]
    if len(by["dictionary"]) != 300 or len(by["ruby_split"]) != 24:
        raise ValueError("Missing dictionary fixtures")
    for row, n in zip(engines, [60, 32, 300, 324, 32, 120, 9], strict=True):
        if row[2] != n:
            raise ValueError(f"Missing observations for {row[0]}")
    styles = [
        item(label, [ok(v[k]) for v in tests], color, "diálogos")
        for k, label, color in zip(
            STYLES,
            ["Contorno", "11 px", "Resplandor", "Serif", "Cursiva"],
            COLORS[:5],
            strict=True,
        )
    ]
    styles.append(item("Los cinco", tests_ok, "#30323a", "diálogos"))
    return engines, styles


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--full", type=Path, default=DOCS / "benchmarks/engines-v2.json.gz")
    p.add_argument("--stress", type=Path, default=DOCS / "benchmarks/stress-v1.json.gz")
    p.add_argument("--out", type=Path, default=DOCS / "benchmark.html")
    args = p.parse_args()
    archive = read_results(ROOT / "historical.json.gz")
    data = history(archive) + list(
        results(read_results(args.full), read_results(args.stress))
    )
    for group in data:
        print(" | ".join(f"{n} {x}/{y}" for n, x, y, _, _ in group))
    template = (ROOT / "chart.html").read_text(encoding="utf-8")
    args.out.write_text(
        template.replace(
            "__DATA__", json.dumps(data, ensure_ascii=False).replace("<", r"\u003c")
        ),
        encoding="utf-8",
    )


if __name__ == "__main__":
    main()
