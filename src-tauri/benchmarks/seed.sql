-- Local fixture only. Reading-independent keys plus a deterministic state mix.
INSERT INTO jiten_frequencies(word,reading,global_rank,vn_rank)
SELECT expression, '', n, n FROM (
    SELECT expression, row_number() OVER (ORDER BY first_id) n
    FROM (SELECT expression, min(id) first_id FROM dict_entries GROUP BY expression)
) WHERE n<=60000;
INSERT INTO known_words(lemma,reading,state,source,updated_at)
SELECT word,'', CASE vn_rank%5 WHEN 0 THEN 'young' WHEN 1 THEN 'mature'
 WHEN 2 THEN 'mastered' WHEN 3 THEN 'blacklisted' ELSE 'new' END,'jiten','2026-01-01'
FROM jiten_frequencies WHERE vn_rank<=50000;
CREATE TABLE tokens(word TEXT PRIMARY KEY, occurrences INTEGER NOT NULL);
INSERT INTO tokens SELECT word,1+vn_rank%23 FROM jiten_frequencies WHERE vn_rank%6=0;
INSERT INTO vns(id,title,exe_path) VALUES (1,'Benchmark','');
INSERT INTO reading_sessions(id,vn_id,started_at) VALUES(1,1,'2026-01-01');
WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n<50000)
INSERT INTO text_lines(session_id,vn_id,content,char_count,captured_at)
SELECT 1,1,'本当に忘れちゃったの？',10,datetime('2026-01-01','+'||n||' seconds') FROM seq;
