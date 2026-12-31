"""Reproducible nagato-ocr evaluation. Requires Pillow and Noto CJK fonts."""

import argparse
import json
import os
import statistics
import subprocess
import tempfile
import unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TEXT = """ううん……誰……？
……リリス……？
まったくもう！たとえ冗談でも傷ついちゃうわ。
「ねーぇ。早く起きて、遅刻するわよ。」
リリスよ。もう忘れたの？
最後の一歩が、どうしても踏み出せなかった。
彼女の瞳に映ったのは、紛れもない僕だった。
あっ、ちょっと待って！置いていかないでよ。
憂鬱な雨の日に薔薇の蕾が綻んだ。
攫われた姫は朧月夜に蘇った。
躊躇う暇もなく、轟音が響き渡る。
珈琲と紅茶、どっちがいい？
パパはパン、ママは豆まきをした。
シーツにソースをこぼしちゃった。
ツンデレなんてもう古いんだからねっ！
カタカナのロと漢字の口、見分けられる？
一人ずつ、ゆっくり進んでください。
魔法使いにだって秘密はあるんだよ。
背中合わせの二人には何も見えなかった。
彼が笑えば、世界は色を取り戻す。
夢なら覚めないで、と願った。
昨日の敵は今日の友。
不思議の国のアリスを読み返す。
それでも僕は君を信じている。""".splitlines()
HOLDOUT = """本当にこれでよかったのだろうか。
『ここから先は立入禁止』
そんなわけ、あるはずないじゃん！
誰も知らない森の奥で。
何度でも、君の名前を呼ぶよ。
さようなら、また明日。
目を覚ますと、そこは病室だった。
あの時の約束を覚えていますか？
蒼い海と白い砂浜。
船がゆっくりと岸を離れていく。
小さな猫が膝に乗ってきた。
世界の終わりを見に行こう。
息を呑むほどの絶景だった。
「ねえ、こっちを向いてよ」
雨音だけが静寂を破った。
大丈夫、きっと何とかなるよ。
微かな気配に振り返った。
置き去りにされた時計の針。
もう二度と離さないから。
彼からの返信はなかった。
一瞬の隙を突かれた！
鍵の掛かった部屋で。
異世界への扉が開く。
嘘つきは泥棒の始まり。
今日は一体どうしたの？
優柔不断にも程がある。
扉の向こうから足音がする。
親友に裏切られるなんて。
やっぱり無理だったのかなあ。
記憶の欠片を拾い集める。
茜色の空に星が滲んだ。
彼の指先は震えていた。
街灯に照らされた横顔。
息を潜めて通り過ぎるのを待った。
選択肢を間違えたらしい。
誰か、助けてください！
今ならまだ間に合うはずだ。
あなたのことが好きです。
何が起きても驚かないでね。
ひとりぼっちの放課後。
「おはようございます、先輩」
こちらこそ、よろしくお願いします。
伝説の剣を手に入れた！
冥界の門は固く閉ざされている。
絶体絶命の危機を乗り越えろ！
想像以上に厄介な相手だ。
翡翠色の宝石が輝いた。
冷たい風が頬を撫でる。
天井から水滴が落ちてきた。
僕たちは同じ夢を見ていたんだ。
遥か彼方に霞む山脈。
何も言わずに頷いた。
「嘘でしょ……そんな……」
どうか忘れないでください。
一緒に帰ろうよ。
笑ってくれてありがとう。
小鳥の囀りが聞こえる。
紅葉の季節になりました。
御伽噺のような結末だった。
これで、ようやく終わりだ。""".splitlines()
MENU = [
    "続きから",
    "はじめから",
    "読込",
    "保存",
    "設定",
    "回想",
    "終了",
    "戻る",
    "誰",
    "夢",
    "声",
    "旅",
]
STYLES = [
    ("normal", 34),
    ("serif", 28),
    ("tiny", 14),
    ("small", 18),
    ("light", 30),
    ("dim", 24),
    ("outline", 32),
    ("italic", 30),
    ("menu", 23),
    ("vertical", 28),
    ("ruby", 32),
    ("dense", 23),
    ("mixed", 26),
    ("noise", 26),
    ("blank", 0),
]


CHALLENGE = """出口と入口を間違えた。
あの子の口は堅い。
ロボットの力を借りよう。
この工場で働いている。
八月の夕暮れが好きだ。
二人だけの秘密だよ。
『遠い日の記憶』を読んだ。
「本当に『嫌だ』って言ったの？」
「まだ終わっていない……
十年前の約束を覚えてる？
成功率は十パーセントです。
残り時間はあと十秒だ。
少女は懐中時計を取り出した。
蒼穹に一筋の光が走った。
硝子の向こうで蝶が舞う。
曖昧な返事に苛立ちを覚えた。
静寂を破る轟音に驚いた。
錆びた鍵で扉を開けた。
鷲が翼を広げる。
南の島に行きたい。
「珈琲を二杯、お願いします」
彼は報われなかった。
麦の種を蒔いた。
君と生きると誓った。
小野寺さんに連絡して。
天宮遥は小さく頷いた。
ミカとエリカは幼馴染だ。
シロとクロは仲良しだ。
凛は笑いながら振り返った。
リリスのこと、忘れたの？
活字の海に溺れそうだ。
黒猫の瞳に月が映る。
窓辺の薔薇が赤く咲いた。
複雑な魔法陣を描く。
躊躇している暇はない。
奇跡を信じて祈り続けた。""".splitlines()


def cases(challenge=False):
    if challenge:
        for style, size in (
            ("normal", 34),
            ("tiny", 14),
            ("micro", 10),
            ("outline", 32),
        ):
            for i in range(0, len(CHALLENGE), 6):
                yield style, size, CHALLENGE[i : i + 6]
        return
    for style, size in STYLES:
        lines = TEXT
        if style == "menu":
            lines = MENU
        elif style == "vertical":
            lines = [
                "春夏秋冬",
                "時は流れる",
                "夢の続き",
                "星が降る夜",
                "風の谷",
                "消えない記憶",
                "遠い空",
                "朝の光",
            ]
        elif style == "mixed":
            lines = [
                "第３章／夜明け",
                "所持金：１２３４円",
                "攻撃力＋５０％",
                "残りＨＰ：９９",
                "２０２６年１２月３１日",
                "Ａルートに進みますか？",
                "セーブ＆ロード",
                "午前０時１５分",
            ]
        elif style == "blank":
            yield style, size, []
            continue
        step = 4 if style == "vertical" else 6
        for i in range(0, len(lines), step):
            yield style, size, lines[i : i + step]

    for i, style in enumerate(
        [
            "serif",
            "tiny",
            "light",
            "outline",
            "italic",
            "dense",
            "dim",
            "noise",
            "normal",
            "small",
        ]
    ):
        yield "holdout-" + style, dict(STYLES)[style], HOLDOUT[6 * i : 6 * i + 6]

    for style, size in (("micro", 10), ("faint", 18), ("UHD", 24), ("border", 24)):
        for i in (0, 6):
            yield style, size, TEXT[i : i + 6]


def generate(folder, challenge=False):
    import random

    from PIL import Image, ImageDraw, ImageFont

    rng = random.Random(2026)
    names = []
    for n, (style, size, lines) in enumerate(cases(challenge)):
        style = style.removeprefix("holdout-")
        name = f"{n}.png"
        names.append(name)
        img = Image.new(
            "RGB", (1280, 720), "#faf5e8" if style == "light" else "#1a1c24"
        )
        if style == "UHD":
            img = Image.new("RGB", (3840, 2160), "#1a1c24")
        draw = ImageDraw.Draw(img)
        if style in ("outline", "noise", "blank"):
            for _ in range(180):
                x, y = rng.randrange(1280), rng.randrange(720)
                draw.ellipse(
                    (x - 120, y - 75, x + 120, y + 75),
                    fill=tuple(rng.randrange(256) for _ in range(3)),
                )
        family = "Serif" if style in ("serif", "small", "light") else "Sans"
        weight = "Bold" if style in ("outline", "italic") else "Regular"

        def font(px, family=family, weight=weight):
            return ImageFont.truetype(f"Noto{family}CJK-{weight}.ttc", px, index=0)

        for i, line in enumerate(lines):
            x, y = (640, 100 + i * 95) if style != "dense" else (640, 205 + i * 28)
            if style == "UHD":
                x, y = 1920, 300 + i * 260
            if style == "border":
                x, y = size * len(line) // 2 + 2, 20 + i * 120
            color = {"faint": "#303039", "light": "#202024", "dim": "#565863"}.get(
                style, "white"
            )
            if style == "vertical":
                for j, c in enumerate(line):
                    draw.text(
                        (990 - 200 * i, 110 + j * size),
                        c,
                        font=font(size),
                        anchor="mm",
                        fill=color,
                    )
                continue
            if style == "ruby" and "彼女" in line:
                draw.text(
                    (x - size * (len(line) / 2 - 1), y - 24),
                    "かのじょ",
                    font=font(13),
                    anchor="mm",
                )
            draw.text(
                (x, y),
                line,
                font=font(size),
                anchor="mm",
                fill=color,
                stroke_width=2 if style in ("outline", "noise") else 0,
                stroke_fill="black",
            )
        if style == "italic":
            img = img.transform(
                img.size,
                Image.Transform.AFFINE,
                (1, 0.27, -97, 0, 1, 0),
                Image.Resampling.BICUBIC,
            )
        img.save(folder / name)
    (folder / "cases").write_text("\n".join(names))


def clean(text):
    return "".join(unicodedata.normalize("NFKC", text).split())


def distance(s, t):
    row = list(range(len(t) + 1))
    for i, a in enumerate(s, 1):
        old, row = row, [i]
        for j, b in enumerate(t, 1):
            row.append(min(old[j] + 1, row[-1] + 1, old[j - 1] + (a != b)))
    return row[-1]


def report(path, challenge=False):
    pages = json.loads(path.read_text())
    totals = {}
    for (style, _, expected), page in zip(cases(challenge), pages, strict=True):
        actual = page["lines"]
        s, t = map(clean, ("".join(expected), "".join(actual)))
        counts = [
            len(s),
            distance(s, t),
            len(expected),
            sum(clean(line) in list(map(clean, actual)) for line in expected),
        ]
        for key in ["holdout" if style.startswith("holdout-") else style, "all"]:
            totals[key] = [x + y for x, y in zip(totals.get(key, [0] * 4), counts)]
    for key, (length, err, lines, exact) in totals.items():
        print(f"{key:10} {err:4}/{length:4} edits   {exact:3}/{lines:3} exact")
    times = sorted(p["ms"] for p in pages)
    print("ms median/p95", statistics.median(times), times[int(len(times) * 0.95)])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--report", type=Path)
    parser.add_argument("--generate", type=Path)
    parser.add_argument(
        "--challenge",
        action="store_true",
        help="Use 36 independent sentences at four rendering settings",
    )
    args = parser.parse_args()
    if args.report:
        report(args.report, args.challenge)
    elif args.generate:
        args.generate.mkdir(exist_ok=True)
        generate(args.generate, args.challenge)
    else:
        with tempfile.TemporaryDirectory() as tmp:
            generate(Path(tmp), args.challenge)
            if not os.environ.get("KOTO_TESSDATA"):
                version = (ROOT / "src-tauri/nagato-ocr.version").read_text().strip()
                print(f"Benchmarking nagato-ocr-{version}", flush=True)
            subprocess.run(
                [
                    "cargo",
                    "test",
                    "--lib",
                    "nagato_ocr::benchmark_pages",
                    "--",
                    "--ignored",
                ],
                cwd=ROOT / "src-tauri",
                env=dict(os.environ, KOTO_BENCH=tmp),
                check=True,
            )
            report(Path(tmp) / "results.json", args.challenge)
