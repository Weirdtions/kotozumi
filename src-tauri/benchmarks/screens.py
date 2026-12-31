"""Render deterministic VN-style frames. Reference text excludes ruby annotations."""

import json

from PIL import Image, ImageDraw, ImageFont

LINES = [
    ("明日", "あした", "まで待てないよ。"),
    ("本当", "ほんとう", "に忘れちゃったの？"),
    ("約束", "やくそく", "したじゃないか。"),
    ("電車", "でんしゃ", "に乗り遅れた。"),
    ("時間", "じかん", "がないんだって！"),
    ("彼女", "かのじょ", "の声が聞こえる。"),
    ("先生", "せんせい", "には言わないでね。"),
    ("名前", "なまえ", "を教えてくれる？"),
    ("秘密", "ひみつ", "にしておいて。"),
    ("部屋", "へや", "の扉が開いた。"),
    ("夜空", "よぞら", "を見上げていた。"),
    ("今日", "きょう", "はもう帰ろう。"),
]


def generate(folder, font):
    cases = []
    for i, (noun, reading, rest) in enumerate(LINES):
        for style in ("clean", "outline", "ruby", "low"):
            low = style == "low"
            w, h = (480, 270) if low else (1280, 720)
            px = (10 + i % 4) if low else (30 + i % 4 * 3)
            image = Image.new("RGB", (w, h), "#26344d")
            d = ImageDraw.Draw(image)
            # Sky, hills, a lit window and a translucent dialogue box.
            d.ellipse(
                (w // 5, h // 9, w // 5 + h // 6, h // 9 + h // 6), fill="#f8c97b"
            )
            d.polygon(
                [(0, h // 2), (w // 3, h // 3), (w, h * 2 // 3), (w, h), (0, h)],
                fill="#435474",
            )
            d.rectangle((w * 2 // 3, h // 4, w * 9 // 10, h), fill="#18243c")
            d.rectangle((w * 3 // 4, h // 3, w * 4 // 5, h // 2), fill="#e8b472")
            d = ImageDraw.Draw(image, "RGBA")
            d.rectangle(
                (0, h * 2 // 3, w, h),
                fill=(14, 11, 30, 100 if style == "outline" else 225),
            )
            text = noun + rest
            face = ImageFont.truetype(font, px, index=0)
            x, y = w // 8 + (i % 3) * px, h * 5 // 6
            if style == "outline":
                d.text(
                    (x + 4, y + 5),
                    text,
                    font=face,
                    anchor="lm",
                    fill="#100d1b",
                    stroke_width=3,
                )
            d.text(
                (x, y),
                text,
                font=face,
                anchor="lm",
                fill="white",
                stroke_width=2 if style == "outline" else 0,
                stroke_fill="black",
            )
            if style == "ruby":
                d.text(
                    (x + px, y - px),
                    reading,
                    font=ImageFont.truetype(font, px // 2, index=0),
                    anchor="mm",
                    fill="white",
                )
            name = f"{style}-{i}.png"
            image.save(folder / name)
            cases.append([name, style, text])
    (folder / "frames.json").write_text(
        json.dumps(cases, ensure_ascii=False), encoding="utf-8"
    )


def extend(folder, font):
    """Keep legacy normalizations separate and add a new cross-font corpus."""
    import runpy
    from pathlib import Path
    from random import Random

    root = Path(__file__).resolve().parents[1]
    spec = runpy.run_path(str(root.parent / "scripts/ocr-bench.py"))
    manifest = folder / "frames.json"
    frames = json.loads(manifest.read_text(encoding="utf-8"))
    for name in ("legacy", "challenge"):
        dest = folder / name
        dest.mkdir()
        challenge = name == "challenge"
        spec["generate"](dest, challenge)
        for i, (style, _, lines) in enumerate(spec["cases"](challenge)):
            frames.append([f"{name}/{i}.png", style, "\n".join(lines)])
    lines = [
        s.split("\t")[2]
        for s in (root / "benchmarks/japanese.tsv")
        .read_text(encoding="utf-8")
        .splitlines()
    ]
    Random(731).shuffle(lines)
    (folder / "corpus").mkdir()
    for i in range(100):
        style = ("serif", "outline", "dim", "small", "light")[i % 5]
        px = 14 if style == "small" else 28
        face = ImageFont.truetype(
            "NotoSerifCJK-Regular.ttc" if style == "serif" else font, px, index=0
        )
        image = Image.new(
            "RGB", (1280, 720), "#f4e6db" if style == "light" else "#202232"
        )
        d = ImageDraw.Draw(image)
        if style == "outline":
            for x in range(0, 1280, 80):
                d.rectangle((x, 0, x + 39, 720), fill="#a99876")
        page = lines[i * 3 : i * 3 + 3]
        for j, line in enumerate(page):
            x = 40 + ((i * 29) % 80)
            assert d.textlength(line, font=face) + x < 1280
            d.text(
                (x, 460 + j * 60),
                line,
                font=face,
                fill={"light": "#152744", "dim": "#686675"}.get(style, "white"),
                stroke_width=2 if style == "outline" else 0,
                stroke_fill="black",
            )
        path = f"corpus/{i}.png"
        image.save(folder / path)
        frames.append([path, style, "\n".join(page)])
    manifest.write_text(json.dumps(frames, ensure_ascii=False), encoding="utf-8")


def stress(folder, font):
    """Paired scenes. Every dialogue must survive the same five treatments."""
    from pathlib import Path
    from random import Random

    from PIL import ImageFilter

    lines = (
        Path(__file__)
        .with_name("dialogue.txt")
        .read_text(encoding="utf-8")
        .splitlines()
    )
    if len(set(lines)) != 60 or len(lines) != 60 or "" in lines:
        raise ValueError("Expected 60 unique dialogue lines")
    cases = []
    (folder / "stress").mkdir()
    for i, line in enumerate([*lines, ""]):
        for style, px in [
            ("outline", 29),
            ("micro", 11),
            ("glow", 21),
            ("serif", 26),
            ("tilt", 24),
        ]:
            image = Image.new("RGB", (960, 540), "#202034")
            d = ImageDraw.Draw(image)
            rng = Random(101 + i)
            if style == "outline":
                for _ in range(60):
                    x, y = rng.randrange(960), rng.randrange(280, 540)
                    d.ellipse(
                        (x - 75, y - 50, x + 75, y + 50),
                        fill=tuple(rng.randrange(36, 230) for _ in range(3)),
                    )
            face = ImageFont.truetype(
                "NotoSerifCJK-Regular.ttc" if style == "serif" else font, px, index=0
            )
            width = d.textlength(line, font=face)
            x = 5 if style == "serif" else int((960 - width) / 2)
            if x + width > 955 or x < 0:
                raise ValueError(line)
            opts = {"font": face, "anchor": "lm"}
            if style == "glow":
                d.text((x, 393), line, fill="#9689f8", stroke_width=2, **opts)
                image = image.filter(ImageFilter.GaussianBlur(3))
                d = ImageDraw.Draw(image)
            d.text(
                (x, 393),
                line,
                fill="#b5aed0" if style == "serif" else "white",
                stroke_width=2 if style == "outline" else 0,
                stroke_fill="#171426",
                **opts,
            )
            if style == "tilt":
                image = image.transform(
                    image.size,
                    Image.Transform.AFFINE,
                    (1, 0.26, -102, 0, 1, 0),
                    Image.Resampling.BICUBIC,
                    fillcolor="#202034",
                )
            name = f"stress/{i}-{style}.png"
            image.save(folder / name)
            cases.append([name, style, line])
    (folder / "frames.json").write_text(
        json.dumps(cases, ensure_ascii=False), encoding="utf-8"
    )
