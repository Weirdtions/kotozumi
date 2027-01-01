"""Score quality once per fixture. Pool timing samples across processes."""

import json
import unicodedata
from collections import defaultdict

from compare import percentiles

METRICS = {
    "nagato": {"ocr", "legacy", "challenge", "corpus"},
    "asakura": {"rules", "segment"},
    "tsukasa": {"dictionary", "ruby_split"},
    "kyon": {"telemetry"},
    "kagami": {"merge_100", "merge_10000", "merge_50000"},
    "miyuki": {"correction"},
    "haruhi": {"sense", "study"},
    "integration": {"lookup", "coverage", "states", "unknown", "history"},
}


def select_runs(doc, engine):
    if engine == "all" or engine == doc.get("engine"):
        return doc["runs"]
    if doc.get("engine") != "all":
        raise ValueError("No matching engine in this archive")
    return [[r for r in run if r["metric"] in METRICS[engine]] for run in doc["runs"]]


def distance(a, b):
    prev = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        row = [i]
        for j, y in enumerate(b, 1):
            row.append(min(prev[j] + 1, row[j - 1] + 1, prev[j - 1] + (x != y)))
        prev = row
    return prev[-1]


def normalize(text):
    return "".join(unicodedata.normalize("NFKC", text).split())


STYLES = ("outline", "micro", "glow", "serif", "tilt")


def stress_groups(rows):
    groups = defaultdict(dict)
    for r in rows:
        key = r["id"].split("-")[0]
        if r["group"] in groups[key] or r["group"] not in STYLES:
            raise ValueError("Unexpected or repeated rendering")
        groups[key][r["group"]] = r
    for group in groups.values():
        if set(group) != set(STYLES) or len({r["want"] for r in group.values()}) != 1:
            raise ValueError("Incomplete paired cases")
    return groups


def quality(key, rows):
    """Return (hits, trials) for each criterion. OCR character credit may be negative."""

    def count(test, items=rows):
        return sum(bool(test(r)) for r in items), len(items)

    def exact(r):
        return r["got"] == r["want"]

    if key == "stress":
        text = [r for r in rows if r["want"]]
        scores = quality("ocr", text)
        scores["blank"] = count(exact, [r for r in rows if not r["want"]])
        if len({r["group"] for r in rows}) > 1:
            groups = stress_groups(rows)
            sets = [
                list(v.values())
                for v in groups.values()
                if next(iter(v.values()))["want"]
            ]
            scores["all-five"] = count(lambda g: all(exact(r) for r in g), sets)
            scores["NFKC-five"] = count(
                lambda g: all(
                    unicodedata.normalize("NFKC", r["got"])
                    == unicodedata.normalize("NFKC", r["want"])
                    for r in g
                ),
                sets,
            )
        return scores
    if key in ("ocr", "legacy", "challenge", "corpus"):
        historical = key in ("legacy", "challenge")
        edits = length = hits = lines = 0
        for r in rows:
            a, b = r["want"], r["got"]
            if historical:
                expected = list(map(normalize, a.splitlines()))
                actual = list(map(normalize, b.splitlines()))
                hits += sum(x in actual for x in expected)
                lines += len(expected)
                a, b = normalize(a), normalize(b)
            else:
                hits += a == b
                lines += 1
            edits += distance(a, b)
            length += len(a)
        scores = {"characters": (length - edits, length), "exact": (hits, lines)}
        if key == "corpus":
            # Preserve whitespace and line order. Do not apply the legacy cleanup.
            def nfkc(s):
                return unicodedata.normalize("NFKC", s)

            scores["NFKC-pages"] = count(lambda r: nfkc(r["want"]) == nfkc(r["got"]))
            pairs = [(r["want"].splitlines(), r["got"].splitlines()) for r in rows]
            scores["NFKC-lines"] = (
                sum(
                    i < len(b) and nfkc(a[i]) == nfkc(b[i])
                    for a, b in pairs
                    for i in range(len(a))
                ),
                sum(len(a) for a, _ in pairs),
            )
            scores["lines"] = (
                sum(
                    i < len(b) and a[i] == b[i] for a, b in pairs for i in range(len(a))
                ),
                sum(len(a) for a, _ in pairs),
            )
        if historical:
            scores["blank"] = count(
                lambda r: not normalize(r["got"]), [r for r in rows if not r["want"]]
            )
        return scores
    if key == "correction":
        return {
            label: count(exact, [r for r in rows if (r["input"] != r["want"]) == need])
            for label, need in [("repair", True), ("preserve", False)]
        }
    if key == "segment":
        return {
            "lemma+span": count(exact),
            "boundary": count(lambda r: r["got"] and r["got"][:2] == r["want"][:2]),
        }
    if key == "dictionary":
        return {"top1": count(exact), "found": count(lambda r: r["hit"])}
    if key == "sense":
        cues = [r for r in rows if r["group"] == "cue"]
        return {
            "before": count(lambda r: r["before"], cues),
            "after": count(lambda r: r["hit"], cues),
            "neutral": count(
                lambda r: r["hit"], [r for r in rows if r["group"] == "neutral"]
            ),
        }
    if key == "lookup":
        return {
            "top1": count(exact),
            "top1+span": count(lambda r: exact(r) and r["span"]),
        }
    if key == "ruby_split":
        return {"alignment": count(exact)}
    if key == "telemetry":
        n = sum(r["events"] for r in rows)
        return {
            "events": (n - sum(r["errors"] for r in rows), n),
            "traces": count(lambda r: r["hit"]),
        }
    if key == "study" or key.startswith("merge_"):
        # Collapse timing repetitions of the same scenario. Any failure counts.
        checks = defaultdict(list)
        for r in rows:
            checks[r["group"] if key == "study" else r["id"] % 3].append(r["hit"])
        return {"scenarios": (sum(map(all, checks.values())), len(checks))}
    if key == "rules":
        return {"recall": count(lambda r: r["hit"])}
    return {}


def aggregate(runs, details=False):
    if not runs or not runs[0]:
        raise ValueError("Empty benchmark")
    groups = defaultdict(list)
    times = defaultdict(list)
    reference = None
    for run in runs:
        observations = []
        for row in run:
            metric = row["metric"]
            keys = [metric]
            if details and "group" in row:
                keys.append(metric + "/" + row["group"])
            for k in keys:
                times[k].append(row["ns"])
                if reference is None:
                    groups[k].append(row)
            observations.append({k: v for k, v in row.items() if k != "ns"})
        if reference is not None and observations != reference:
            raise ValueError("Outputs differ between repetitions")
        reference = observations
    for key, rows in groups.items():
        scores = quality(key.split("/")[0], rows)
        yield (
            key,
            percentiles(times[key]),
            {k: v for k, v in scores.items() if v[1]},
            len(times[key]),
        )


def summarize(runs, details=False, misses=False):
    print("KonaBench 1.0")
    print(
        "metric                      n      p50 ms      p95 ms      p99 ms     quality"
    )
    measurements = list(aggregate(runs, details))
    for key, p, scores, n in measurements:
        info = "  ".join(f"{k} {x}/{y} ({x / y:.2%})" for k, (x, y) in scores.items())
        if "characters" in scores:
            x, y = scores["characters"]
            info += f"  CER {1 - x / y:.2%}"
        print(f"{key:24} {n:5} " + " ".join(f"{q:11.6f}" for q in p), info)

    for name, score, label in scorecard(measurements):
        print(f"{name:10} {score:6.2f}/100  {label}")

    if misses:
        for r in runs[0]:
            scores = quality(r["metric"], [r])
            if any(x != y for k, (x, y) in scores.items() if k != "before"):
                print(json.dumps(r, ensure_ascii=False))


def scorecard(measurements):
    """One declared primary outcome per engine, separate from latency."""
    scores = {k: s for k, _, s, _ in measurements}

    def rate(key, field):
        x, y = scores[key][field]
        return x / y

    for name, key, field in (
        ("Nagato", "stress", "all-five"),
        ("Nagato", "corpus", "exact"),
        ("Miyuki", "correction", "repair"),
        ("Asakura", "segment", "lemma+span"),
        ("Tsukasa", "dictionary", "top1"),
        ("Haruhi", "sense", "after"),
        ("Kyon", "telemetry", "traces"),
        ("Kagami", "merge_50000", "scenarios"),
    ):
        if key not in scores:
            continue
        value = rate(key, field)
        if name == "Miyuki":
            value = (value + rate(key, "preserve")) / 2
            field = "mean repair and preservation"
        elif name == "Kagami":
            value = (
                sum(rate(f"merge_{size}", field) for size in (100, 10000, 50000)) / 3
            )
            field = "merge scenarios across three sizes"
        elif name == "Nagato":
            field = (
                "strict five-style match"
                if key == "stress"
                else "strict three-line page match"
            )
        elif name == "Haruhi":
            field = "contextual top sense on cued cases"
        yield name, value * 100, field
