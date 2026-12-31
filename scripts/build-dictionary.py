"""Build the bundled Japanese-English dictionary. Run from the project root."""
import hashlib
import json
from pathlib import Path
import sqlite3
import tempfile
import urllib.request
import zipfile
import sys

release = "3.6.2%2B20261228215504"
url = f"https://github.com/scriptin/jmdict-simplified/releases/download/{release}/jmdict-eng-{release}.json.zip"
digest = "774e75019d483ae92bd1eb8b1065c33b862566bb12c7bc336fec05560dd3f4e4"
root = Path("src-tauri")


def hira(text):
    return "".join(chr(ord(c)-96) if "ァ" <= c <= "ヶ" or c in "ヽヾ" else c for c in text)


def dump(items):
    return json.dumps(items, ensure_ascii=False, separators=(",", ":"))


def matches(restriction, value):
    return "*" in restriction or value in restriction


def build(source, output):
    if hashlib.sha256(source.read_bytes()).hexdigest() != digest:
        raise ValueError("Unexpected JMdict archive")
    db = sqlite3.connect(output)
    db.executescript((root/"migrations/0002_dictionary.sql").read_text())
    db.execute("INSERT INTO dict_sources(id,name,format,revision,imported_at) VALUES (1,'JMdict (EN) · EDRDG','JMdict','2026-12-28','2026-12-28')")
    with zipfile.ZipFile(source) as archive, archive.open(archive.namelist()[0]) as lines:
        for line in lines:
            if not line.startswith(b'{"id":'):
                continue
            word, _ = json.JSONDecoder().raw_decode(line.decode())
            for kana in word["kana"]:
                reading = kana["text"]
                forms = [k for k in word["kanji"] if matches(kana["appliesToKanji"], k["text"])] or [kana]
                for form in forms:
                    expression = form["text"]
                    tags, glosses = [], []
                    for sense in word["sense"]:
                        if matches(sense["appliesToKanji"], expression) and matches(sense["appliesToKana"], reading):
                            tags.extend(sense["partOfSpeech"])
                            glosses.append("; ".join(g["text"] for g in sense["gloss"]))
                    if not glosses:
                        continue
                    score = int(form["common"]) + int(kana["common"])
                    row = db.execute("INSERT INTO dict_entries VALUES(NULL,1,?,?,?,?,?,?)",
                        (expression, reading if reading != expression else "", hira(reading),
                         dump(list(dict.fromkeys(tags))), score, dump(glosses)))
                    db.executemany("INSERT INTO dict_lookup_index VALUES (?,?)",
                        [(k, row.lastrowid) for k in sorted({expression, reading, hira(reading), hira(expression)})])
    db.execute("UPDATE dict_sources SET entry_count=(SELECT count(*) FROM dict_entries)")
    count = db.execute("SELECT entry_count FROM dict_sources").fetchone()[0]
    if count < 200000:
        raise ValueError("Incomplete dictionary")
    db.commit()
    db.execute("VACUUM")
    db.close()
    print(count, "entries,", output.stat().st_size, "bytes")
    with zipfile.ZipFile(root/"resources/jmdict.zip", "w", compression=zipfile.ZIP_DEFLATED) as z:
        z.writestr("jmdict.sqlite", output.read_bytes())


with tempfile.TemporaryDirectory() as tmp:
    source = Path(sys.argv[1]) if len(sys.argv)>1 else Path(tmp)/"source.zip"
    if len(sys.argv)==1:
        urllib.request.urlretrieve(url, source)
    build(source, Path(tmp)/"jmdict.sqlite")
