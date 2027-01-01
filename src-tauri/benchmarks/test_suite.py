"""Checks for benchmark invariants independent of desktop and Rust builds."""

import unittest
from collections import Counter
from pathlib import Path

from compare import percentiles
from score import distance


class SuiteTests(unittest.TestCase):
    def test_unicode_cer_is_strict(self):
        self.assertEqual(distance("忘れたの？", "忘れたの?"), 1)
        self.assertEqual(distance("日本語", ""), 3)
        self.assertEqual(distance("空", "青空"), 1)
        self.assertEqual(distance("夢", "夢"), 0)

    def test_nearest_rank(self):
        self.assertEqual(
            percentiles([i * 1_000_000 for i in range(100, 0, -1)]), [50, 95, 99]
        )

    def test_gold_annotations(self):
        rows = (
            Path(__file__)
            .with_name("japanese.tsv")
            .read_text(encoding="utf-8")
            .splitlines()
        )
        ids, texts, groups = set(), set(), Counter()
        for row in rows:
            number, author, text, offset, surface, lemma, group = row.split("\t")
            self.assertTrue(author and lemma and surface)
            self.assertTrue(text.startswith(surface, int(offset)))
            ids.add(int(number))
            texts.add(text)
            groups[group] += 1
        self.assertEqual((len(rows), len(ids), len(texts)), (300, 300, 300))
        self.assertGreaterEqual(groups["contraction"], 40)

    def test_upgrade_keeps_history_ties_and_excludes_deleted_words(self):
        import sqlite3

        root = Path(__file__).resolve().parents[1]
        with sqlite3.connect(":memory:") as db:
            for version in range(1, 5):
                migration = next((root / "migrations").glob(f"{version:04d}_*.sql"))
                db.executescript(migration.read_text())
            db.executescript("""
                INSERT INTO known_words (lemma,state,source,updated_at,deleted_at) VALUES
                ('花','mastered','manual','1',NULL),('雪','young','anki','1','2'),
                ('月','new','jiten','1',NULL);
                CREATE TABLE tokens(word TEXT PRIMARY KEY,occurrences INTEGER);
                INSERT INTO tokens VALUES ('花',3),('雪',2),('月',1);
                INSERT INTO vns(id,title,exe_path) VALUES (1,'Fixture','');
                INSERT INTO reading_sessions(id,vn_id,started_at) VALUES(1,1,'2026');
                INSERT INTO text_lines(session_id,vn_id,content,captured_at)
                VALUES (1,1,'花','2026'),(1,1,'月','2026');
            """)
            db.executescript((root / "migrations/0005_reader_indexes.sql").read_text())
            self.assertEqual(db.execute("PRAGMA integrity_check").fetchone(), ("ok",))
            self.assertEqual(
                db.execute((root / "benchmarks/coverage.sql").read_text()).fetchone(),
                (1, 3, 3, 6),
            )
            counts = db.execute(
                "SELECT state,count(*) FROM known_words WHERE deleted_at IS NULL GROUP BY state ORDER BY state"
            )
            self.assertEqual(counts.fetchall(), [("mastered", 1), ("new", 1)])
            latest = db.execute(
                "SELECT content FROM text_lines ORDER BY captured_at DESC,id DESC LIMIT 1"
            )
            self.assertEqual(latest.fetchone(), ("月",))

    def test_ocr_protocols_and_blank(self):
        from score import quality

        rows = [{"want": "誰？", "got": "誰?"}, {"want": "", "got": "犬"}]
        self.assertEqual(quality("legacy", rows)["exact"], (1, 1))
        self.assertEqual(quality("legacy", rows)["blank"], (0, 1))
        self.assertEqual(quality("corpus", rows)["exact"], (0, 2))

    def test_repeat_does_not_inflate_accuracy(self):
        from score import aggregate

        a = {"metric": "rules", "hit": True, "ns": 3}
        b = dict(a, ns=5)
        _, _, scores, n = next(aggregate([[a], [b]]))
        self.assertEqual((scores["recall"], n), ((1, 1), 2))
        with self.assertRaises(ValueError):
            list(aggregate([[a], [dict(b, hit=False)]]))

    def test_regressions_include_subgroups_and_optional_latency(self):
        from check import check

        def doc(hits, ns):
            return {
                "suite": 2,
                "frames": "x",
                "fixtures": {},
                "engine": "asakura",
                "platform": "cpu",
                "cpu_affinity": [0],
                "corpus": "x",
                "runs": [
                    [
                        {"metric": "rules", "group": str(i), "hit": h, "ns": ns}
                        for i, h in enumerate(hits)
                    ]
                ],
            }

        base = doc([True, False], 100)
        self.assertFalse(check(base, doc([True, True], 300)))
        self.assertTrue(check(base, doc([False, True], 100)))
        self.assertTrue(check(base, doc([True, False], 121), 20))
        with self.assertRaises(ValueError):
            check(base, dict(base, fixtures={"a": 42}))

    def test_annotations_are_consistent(self):
        root = Path(__file__).parent
        for row in (root / "ruby.tsv").read_text(encoding="utf-8").splitlines():
            text, kana, expected = row.split("\t")
            pairs = [r.split(":") for r in expected.split("|")]
            self.assertEqual("".join(b for b, _ in pairs), text)

            def hira(s):
                return "".join(chr(ord(c) - 96) if "ァ" <= c <= "ヶ" else c for c in s)

            self.assertEqual(hira("".join(r or b for b, r in pairs)), hira(kana))
        for row in (root / "correction.tsv").read_text(encoding="utf-8").splitlines():
            _, text, c, alt, want = row.split("\t")
            self.assertIn(c, text)
            self.assertEqual((len(c), len(alt), len(text)), (1, 1, len(want)))

    def test_scorecard_balances_correction_and_preservation(self):
        from score import aggregate, scorecard

        rows = [
            {"metric": "correction", "ns": 1, "input": x, "want": "猫", "got": "犬"}
            for x in ("猫", "犬", "犬")
        ]
        rows[0]["got"] = "猫"
        self.assertEqual(next(scorecard(aggregate([rows])))[1], 50)

    def test_strict_page_score_counts_missing_line(self):
        from score import quality

        scores = quality("corpus", [{"want": "朝\n夜\n夢", "got": "朝\n夜"}])
        self.assertEqual(scores["lines"], (2, 3))
        self.assertEqual(scores["exact"], (0, 1))

    def test_isolated_quality_against_full_baseline(self):
        from check import check

        rows = [
            {"metric": "rules", "hit": True, "ns": 3},
            {"metric": "ocr", "want": "猫", "got": "猫", "ns": 3},
        ]
        base = {
            "suite": 2,
            "engine": "all",
            "frames": "a",
            "fixtures": {},
            "corpus": "x",
            "runs": [rows],
        }
        isolated = dict(base, engine="asakura", frames="b", runs=[rows[:1]])
        self.assertFalse(check(base, isolated))
        with self.assertRaises(ValueError):
            check(base, isolated, 10)

    def test_nfkc_keeps_spaces_and_line_order(self):
        from score import quality

        rows = [
            {"want": "誰？", "got": "誰?"},
            {"want": "誰 だ", "got": "誰だ"},
            {"want": "朝\n夜", "got": "夜\n朝"},
        ]
        scores = quality("corpus", rows)
        self.assertEqual(scores["NFKC-pages"], (1, 3))
        self.assertEqual(scores["NFKC-lines"], (1, 4))
        self.assertEqual(scores["exact"], (0, 3))

    def test_strict_gate_rejects_a_hidden_swap(self):
        from check import check

        def document(hits):
            rows = [
                {"metric": "rules", "id": i, "hit": v, "ns": 1}
                for i, v in enumerate(hits)
            ]
            return {
                "suite": 2,
                "engine": "asakura",
                "frames": "x",
                "fixtures": {},
                "corpus": "x",
                "runs": [rows] * 3,
            }

        old = document([True, False])
        new = document([False, True])
        self.assertFalse(check(old, new))
        self.assertTrue(check(old, new, strict=True))
        with self.assertRaises(ValueError):
            check(old, dict(new, runs=new["runs"][:1]), strict=True)

    def test_five_renderings_require_unanimity(self):
        from score import STYLES, quality

        rows = [
            {"id": f"stress/0-{s}.png", "group": s, "got": "何？", "want": "何？"}
            for s in STYLES
        ]
        rows[2]["got"] = "何?"
        scores = quality("stress", rows)
        self.assertEqual(scores["all-five"], (0, 1))
        self.assertEqual(scores["NFKC-five"], (1, 1))
        with self.assertRaises(ValueError):
            quality("stress", rows[:-1])

    def test_leaderboard_uses_only_exact_text_pages(self):
        from compare import read_results
        from leaderboard import history

        archive = read_results(Path(__file__).with_name("historical.json.gz"))
        scores = history(archive)
        self.assertEqual(len(scores), 8)
        self.assertEqual(scores[0][:3], ["PP-OCRv6 small", 44, 68])
        self.assertEqual({r[0]: r[1] for r in scores}["Nagato 1.6"], 18)
        self.assertTrue(all(r[2] == 68 for r in scores))
        archive["pages"][0][2] = "誰？"
        outputs = archive["predictions"]["Nagato 1.6"]
        outputs[0] = "誰?"
        before = {r[0]: r[1] for r in history(archive)}
        outputs[0] = "誰？"
        after = {r[0]: r[1] for r in history(archive)}
        self.assertEqual(after["Nagato 1.6"], before["Nagato 1.6"] + 1)

    def test_leaderboard_groups_versions_by_family(self):
        from leaderboard import family

        for group, names in {
            "Nagato": ("Nagato 1.6", "Nagato 2.0"),
            "Meiki": ("Meiki initial", "Meiki optimized", "Meiki + Miyuki"),
            "PP-OCR": ("PP-OCRv4 JP", "PP-OCRv6 small"),
            "Tesseract": ("Tesseract Fast", "Tesseract Best"),
        }.items():
            self.assertEqual({family(name) for name in names}, {group})
        with self.assertRaises(ValueError):
            family("Unclassified")

    def test_target_requires_54_dialogues_and_clean_controls(self):
        from check import target_failures
        from score import STYLES

        rows = [
            {
                "id": f"{i}-{style}",
                "group": style,
                "want": str(i) if i else "",
                "got": str(i) if i else "",
            }
            for i in range(61)
            for style in STYLES
        ]
        doc = {"engine": "stress", "runs": [rows] * 3}
        for i in range(1, 7):
            rows[i * 5]["got"] = "?"
        self.assertFalse(target_failures(doc, 90))
        rows[35]["got"] = "?"
        self.assertTrue(target_failures(doc, 90))
        rows[35]["got"] = "7"
        rows[0]["got"] = "?"
        self.assertTrue(target_failures(doc, 90))

    def test_steam_dialogue_scores_are_distinct(self):
        from real import digest, matches

        targets = [(len(t), digest(t.encode())) for t in ("本当？", "本当?", "本当")]
        self.assertEqual(matches("名前\n本 当？", targets), [True, True, True])
        self.assertEqual(matches("本当?", targets), [False, True, True])
        self.assertEqual(matches("本当！", targets), [False, False, True])
        self.assertFalse(any(matches("木当？", targets)))

    def test_steam_controls_and_repeatability(self):
        from real import report

        cases = [{"file": "test.jpg", "targets": []}]
        runs = [[{"id": "test.jpg", "got": x, "ns": 1}] for x in ("", "例")]
        with self.assertRaises(ValueError):
            report(cases, runs, Path(__file__))

    def test_reconstructed_chart(self):
        from compare import read_results
        from leaderboard import DOCS, ROOT, history
        from reconstruct import REVISIONS

        archive = read_results(ROOT / "historical.json.gz")
        full = read_results(DOCS / "benchmarks/nagato-2.0-full.json.gz")
        run = read_results(ROOT / "reconstructed.json.gz")
        rows = history(archive, full, run)
        self.assertEqual(len(rows), 14)
        self.assertEqual([s["revision"] for s in run["snapshots"]], REVISIONS)
        self.assertEqual(
            {name: hits for name, hits, total, family, source in rows
             if source and total == 68 and family == "Nagato"},
            dict(zip([f"Nagato R{i}" for i in range(1, 6)], [15, 15, 8, 17, 18], strict=True)),
        )
        with self.assertRaises(ValueError):
            history(archive, full, dict(run, passes=1))
        with self.assertRaises(ValueError):
            history(archive, full, dict(run, frames="different"))
        with self.assertRaises(ValueError):
            history(archive, full, dict(run, snapshots=run["snapshots"][:1] * 5))
