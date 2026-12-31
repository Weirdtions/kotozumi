-- Local proxy only. Return known/total counts for types and weighted tokens.
SELECT count(k.lemma),count(*),sum(CASE WHEN k.lemma IS NOT NULL THEN t.occurrences ELSE 0 END),sum(t.occurrences)
FROM tokens t LEFT JOIN known_words k ON k.lemma=t.word AND k.reading=''
AND k.deleted_at IS NULL AND k.state IN ('young','mature','mastered');
