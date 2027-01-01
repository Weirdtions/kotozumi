"""Build the release suite, run isolated repetitions, and summarize raw JSON."""

import argparse
import gzip
import hashlib
import json
import os
import platform
import subprocess
import sys
import tempfile
from pathlib import Path

from compare import read_results
from score import METRICS, select_runs, summarize

ROOT = Path(__file__).resolve().parents[1]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--binary", type=Path, help="Already built release example")
    parser.add_argument(
        "--font",
        type=Path,
        default=Path("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"),
    )
    parser.add_argument("--report", action="store_true")
    parser.add_argument(
        "--engine",
        choices=["all", "stress", *METRICS],
        default="all",
    )
    parser.add_argument("--details", action="store_true")
    parser.add_argument(
        "--misses", action="store_true", help="Print failed cases as JSON lines"
    )
    args = parser.parse_args()
    if args.report:
        summarize(
            select_runs(read_results(args.output), args.engine),
            args.details,
            args.misses,
        )
        return
    if args.runs < 1 or args.output.exists():
        parser.error("Choose a positive run count and a new output filename.")
    exe = args.binary
    if not exe:
        subprocess.run(
            [
                "cargo",
                "build",
                "--locked",
                "--release",
                "--features",
                "benchmarks",
                "--example",
                "suite",
            ],
            cwd=ROOT,
            check=True,
        )
        meta = json.loads(
            subprocess.check_output(
                ["cargo", "metadata", "--format-version", "1", "--no-deps"], cwd=ROOT
            )
        )
        exe = (
            Path(meta["target_directory"])
            / "release"
            / "examples"
            / ("suite.exe" if os.name == "nt" else "suite")
        )
    runs = []
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        visual = args.engine in ("all", "nagato", "stress")
        if visual:
            import PIL
            from screens import extend, generate, stress

            if args.engine == "stress":
                stress(folder, str(args.font))
            else:
                generate(folder, str(args.font))
                extend(folder, str(args.font))
        else:
            (folder / "frames.json").write_text("[]")
        fixture = hashlib.sha256()
        for path in sorted(p for p in folder.rglob("*") if p.is_file()):
            fixture.update(path.read_bytes())
        for i in range(args.runs):
            print(f"Pass {i + 1}/{args.runs}", file=sys.stderr, flush=True)
            runs.append(
                json.loads(
                    subprocess.check_output(
                        [exe.resolve(), folder, args.engine], cwd=ROOT
                    )
                )
            )
        required = (
            set.union(*METRICS.values())
            if args.engine == "all"
            else {"stress"}
            if args.engine == "stress"
            else METRICS[args.engine]
        )
        for run in runs:
            if {r["metric"] for r in run} != required:
                raise ValueError("Wrong suite binary or incomplete metrics")
        data = {
            "binary": digest(exe),
            "frames": fixture.hexdigest(),
            "font": digest(args.font) if visual else None,
            "suite": 2,
            "benchmark": "KonaBench 1.0",
            "engine": args.engine,
            "nagato": (ROOT / "nagato-ocr.version").read_text().strip(),
            "fixtures": {
                p.name: digest(p)
                for pattern in ("*.tsv", "*.sql", "stateful.rs", "engines.rs")
                for p in sorted((ROOT / "benchmarks").glob(pattern))
            },
            "cpu_affinity": sorted(os.sched_getaffinity(0))
            if hasattr(os, "sched_getaffinity")
            else None,
            "corpus": digest(ROOT / "benchmarks/japanese.tsv"),
            "pillow": PIL.__version__ if visual else None,
            "platform": platform.platform(),
            "runs": runs,
        }
    if args.engine == "stress":
        data["fixtures"]["dialogue.txt"] = digest(ROOT / "benchmarks/dialogue.txt")
    raw = json.dumps(data, ensure_ascii=False).encode()
    args.output.write_bytes(
        gzip.compress(raw, mtime=0) if args.output.suffix == ".gz" else raw
    )
    summarize(runs, args.details, args.misses)


if __name__ == "__main__":
    main()
