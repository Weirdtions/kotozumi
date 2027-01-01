"""Build local pre-versioned OCR snapshots without changing the application checkout."""

import argparse
import gzip
import hashlib
import json
import shutil
import subprocess
from pathlib import Path

from compare import read_results

ROOT = Path(__file__).resolve().parents[1]
REVISIONS = [
    "ea6b42034293a24399964a8036e7aebb2e162ea1",
    "0152f64ee5b7c2da81f74b570680f1598c346b55",
    "7678194a67aee7d6eefcb3e062159b60d4793dee",
    "f0ca0c38690ad83682a6e9c2e835dff3e9495bf1",
    "bcbf494d6da8f70ac07a288e0229c51747926431",
]
SCREEN = "src/commands/ocr/screen"


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)


def blob(rev, path):
    return git("show", f"{rev}:src-tauri/{path}").decode()


def section(source, begin, end):
    start = source.index(begin)
    return source[start : source.index(end, start)]


def prepare(folder):
    src = folder / "src"
    src.mkdir(parents=True, exist_ok=True)
    deps = (
        "ort",
        "image",
        "sudachi",
        "sha2",
        "tempfile",
        "tokio",
        "zip",
        "tracing",
        "serde_json",
        "regex",
    )
    lines = (ROOT / "Cargo.toml").read_text().splitlines()
    (folder / "Cargo.toml").write_text(
        '[package]\nname="kona-history"\nversion="0.1.0"\nedition="2021"\n[dependencies]\n'
        + "\n".join(l for l in lines if l.partition(" =")[0] in deps)
        + "\n"
    )
    shutil.copyfile(ROOT / "Cargo.lock", folder / "Cargo.lock")
    last = REVISIONS[-1]
    clean = blob(last, "src/texthook/cleaner.rs")
    cleaner = section(clean, "pub fn is_reading_char", "\n}") + "\n}"
    morph = blob(last, "src/dictionary/morphology.rs")
    (src / "dictionary").mkdir(exist_ok=True)
    (src / "dictionary/morphology.rs").write_text(
        morph[: morph.index("pub fn prepare")]
        + morph[morph.index("pub(crate) fn ocr_cost") :]
    )
    main = (
        "#![allow(dead_code, unused_imports)]\nmod texthook { pub mod cleaner { "
        + cleaner
        + " } }\nmod dictionary {pub mod morphology;}\n"
    )
    ids = []
    for index, rev in enumerate(REVISIONS):
        key = f"v{index}"
        module = src / key
        module.mkdir(exist_ok=True)
        screen = blob(rev, SCREEN + ".rs")
        # Keep the original filters, order, geometry and dialogue extraction.
        body = section(screen, "#[derive(Default, Debug", "fn lines(tsv:")
        body = body[body.rindex("#[derive", 0, body.index("struct Line {")) :]
        body += section(screen, "impl Frame {", "\n    }") + "\n    }\n}\n"
        body += section(screen, "fn straighten(", "pub(super) async fn analyze(")
        (module / "mod.rs").write_text("use image::GrayImage; pub mod meiki;\n" + body)
        path = SCREEN + "/meiki.rs"
        meiki = blob(rev, path).split("#[tokio::test]")[0]
        meiki = meiki.replace("pub(in crate::commands::ocr)", "pub(crate)").replace(
            "../../../../resources/", "../../resources/"
        )
        (module / "meiki.rs").write_text(meiki)
        if rev == last:
            (module / "meiki").mkdir(exist_ok=True)
            for child in ("context", "paddle"):
                text = blob(rev, SCREEN + f"/meiki/{child}.rs")
                (module / f"meiki/{child}.rs").write_text(
                    text.replace("../../../../../resources/", "../../../resources/")
                )
        if cleaner not in blob(rev, "src/texthook/cleaner.rs"):
            raise ValueError("Reading character filter differs")
        for file in (
            "meiki/detect.onnx",
            "meiki/horizontal.onnx",
            "meiki/vertical.onnx",
            *(
                ("paddle/PP-OCRv6_rec_small.onnx", "sudachi/core.zip")
                if rev == last
                else ()
            ),
        ):
            asset = "resources/" + file
            if git("hash-object", asset) != git(
                "rev-parse", f"{rev}:src-tauri/{asset}"
            ):
                raise ValueError(f"Changed model {asset}")
            dest = folder / asset
            dest.parent.mkdir(parents=True, exist_ok=True)
            if not dest.exists():
                dest.symlink_to(ROOT / asset)
        main += f"mod {key};\n"
        ids.append(git("rev-parse", f"{rev}:src-tauri/{path}").decode().strip())
    main += """
#[tokio::main]
async fn main() {
    let index: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let mut output=Vec::new();
    for i in 0..69 {
        let img=image::open(format!("frames/legacy/{i}.png")).unwrap();
        let text=match index {
"""
    for i in range(len(ids)):
        main += f"{i}=>v{i}::meiki::analyze(img,String::new(),1).await.unwrap().dialogue(0,100),\n"
    main += '_=>unreachable!(),};output.push(text); }println!("{}",serde_json::to_string(&output).unwrap());}'
    (src / "main.rs").write_text(main)
    return ids


def main():
    from screens import extend, generate

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("workdir", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    folder = args.workdir.resolve()
    if folder.exists() and any(folder.iterdir()):
        parser.error("Choose an empty scratch directory")
    if args.output.exists():
        parser.error("Choose a new output file")
    ids = prepare(folder)
    subprocess.run(["cargo", "build", "--release"], cwd=folder, check=True)
    frames = folder / "frames"
    frames.mkdir()
    font = "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"
    generate(frames, font)
    extend(frames, font)
    digest = hashlib.sha256()
    for p in sorted(p for p in frames.rglob("*") if p.is_file()):
        digest.update(p.read_bytes())
    baseline = read_results(ROOT.parent / "docs/benchmarks/engines-v2.json.gz")
    if digest.hexdigest() != baseline["frames"]:
        raise ValueError("Rendered frames differ from archived benchmark")
    pages = read_results(ROOT / "benchmarks/historical.json.gz")["pages"]
    if [
        r
        for r in json.loads((frames / "frames.json").read_text())
        if r[0].startswith("legacy/")
    ] != pages:
        raise ValueError("Page references differ")
    doc = {"frames": baseline["frames"], "passes": 3, "snapshots": []}
    for index, (rev, source) in enumerate(zip(REVISIONS, ids, strict=True)):
        runs = []
        for i in range(3):
            outputs = json.loads(
                subprocess.check_output(
                    ["target/release/kona-history", str(index)], cwd=folder
                )
            )
            print(
                source[:8],
                i + 1,
                sum(s == r[2] for s, r in zip(outputs, pages, strict=True) if r[2]),
                flush=True,
            )
            runs.append(outputs)
        if runs[1:] != runs[:-1]:
            raise ValueError("Unstable OCR predictions")
        doc["snapshots"].append({"revision": rev, "source": source, "outputs": runs[0]})
    with args.output.open("xb") as output:
        output.write(
            gzip.compress(json.dumps(doc, ensure_ascii=False).encode(), mtime=0)
        )


if __name__ == "__main__":
    main()
