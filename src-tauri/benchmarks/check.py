"""Reject quality losses and optionally flag P95 regressions on comparable hosts."""

import argparse

from compare import read_results
from score import aggregate, quality, select_runs


def check(base, current, budget=None, strict=False):
    subset = base.get("engine") == "all" and current.get("engine") != "all"
    if subset and current["engine"] == "stress":
        raise ValueError("Compare stress against the paired stress archive")
    if subset:
        if budget is not None:
            raise ValueError("Latency comparisons require identical engine modes")
        mode = current["engine"]
        base = dict(base, engine=mode, runs=select_runs(base, mode))
        if mode != "nagato":
            base["frames"] = current["frames"]
    for k in ("suite", "engine", "frames", "fixtures", "corpus"):
        if k not in base or base[k] != current.get(k):
            raise ValueError(f"Incompatible {k}")
    if budget is not None:
        for k in ("platform", "cpu_affinity"):
            if base[k] != current[k]:
                raise ValueError(f"Different {k} for latency check")

    def cases(doc):
        return [
            {
                k: r[k]
                for k in (
                    "metric",
                    "group",
                    "id",
                    "want",
                    "input",
                    "text",
                    "vertical",
                    "term",
                    "timeout",
                    "events",
                )
                if k in r
            }
            for r in doc["runs"][0]
        ]

    if cases(base) != cases(current):
        raise ValueError("Different cases or reference labels")

    def metrics(doc):
        return {k: (p, s) for k, p, s, _ in aggregate(doc["runs"], True)}

    a, b = metrics(base), metrics(current)
    if a.keys() != b.keys():
        raise ValueError("Metric or subgroup mismatch")
    errors = []
    for k, (p, s) in a.items():
        q, t = b[k]
        if s.keys() != t.keys():
            raise ValueError(f"Missing score for {k}")
        for criterion, (hits, total) in s.items():
            now, n = t[criterion]
            if n != total:
                raise ValueError(f"Different sample size for {k}")
            if now < hits:
                errors.append(f"{k} {criterion} {hits}/{n} -> {now}/{n}")
        if budget is not None and "/" not in k and q[1] > p[1] * (1 + budget / 100):
            errors.append(f"{k} P95 {p[1]:.6f} -> {q[1]:.6f} ms")
    if strict:
        if min(len(base["runs"]), len(current["runs"])) < 3:
            raise ValueError("Strict checks require at least three processes")
        for i, (old, new) in enumerate(
            zip(base["runs"][0], current["runs"][0], strict=True)
        ):
            metric = old["metric"]
            label = f"{metric} {old.get('id', i)}"
            if "value" in old and old["value"] != new["value"]:
                errors.append(f"{label} changed result")
            if (
                metric in ("legacy", "challenge")
                and old["got"] == old["want"] != new["got"]
            ):
                errors.append(f"{label} lost literal match")
            new_scores = quality(metric, [new])
            for criterion, (hits, n) in quality(metric, [old]).items():
                if n and criterion != "before" and new_scores[criterion][0] < hits:
                    errors.append(f"{label} lost {criterion}")
    return errors


def target_failures(doc, target):
    if not 0 <= target <= 100 or doc["engine"] != "stress" or len(doc["runs"]) < 3:
        raise ValueError("Use a 0–100 target with at least three stress runs")
    errors = []
    for i, rows in enumerate(doc["runs"], 1):
        scores = quality("stress", rows)
        hits, total = scores["all-five"]
        if (
            total != 60
            or len({r["want"] for r in rows if r["want"]}) != 60
            or scores["blank"] != (5, 5)
        ):
            errors.append(
                f"Pass {i}: expected 60 distinct dialogues and five clean controls"
            )
        if hits * 100 < target * total:
            errors.append(f"Pass {i}: {hits}/{total} below {target}%")
    return errors


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base")
    parser.add_argument("current")
    parser.add_argument("--p95-percent", type=float)
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Reject individual losses even if offset by wins",
    )
    parser.add_argument(
        "--target", type=float, help="Minimum all-five percentage on every stress pass"
    )
    args = parser.parse_args()
    current = read_results(args.current)
    failures = check(
        read_results(args.base),
        current,
        args.p95_percent,
        args.strict,
    )
    if args.target is not None:
        failures.extend(target_failures(current, args.target))
    if failures:
        raise SystemExit("\n".join(failures))
    print("No measured regressions against the selected thresholds.")
