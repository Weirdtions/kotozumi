//! Prefer explicit collocations over guesses from an isolated homograph.
//! Each rule is (lemma, adjacent cue, preferred reading, English gloss fragment).
use crate::dictionary::lookup::Selection;

const RULES: &[(&str, &str, &str, &str)] = &[
    ("開く", "ドアが|扉が|窓が|鍵が|門が|口が|店が", "あく", ""),
    (
        "開く",
        "本を|扉を|窓を|ドアを|目を|手を|口を|心を|傘を",
        "ひらく",
        "to open",
    ),
    (
        "開く",
        "会議を|会を|パーティーを|集会を",
        "ひらく",
        "meeting",
    ),
    ("開く", "花が|蕾が", "ひらく", "bloom"),
    ("開く", "口座を", "ひらく", "account"),
    (
        "辛い",
        "カレーが|カレーは|料理が|料理は|唐辛子は|キムチは|味が",
        "からい",
        "spicy",
    ),
    (
        "辛い",
        "別れが|別れは|一人は|人生は|仕事が|気持ちが|生活が",
        "つらい",
        "",
    ),
    (
        "弾く",
        "ピアノを|ギターを|楽器を|バイオリンを|曲を",
        "ひく",
        "to play",
    ),
    ("弾く", "水を|雨を", "はじく", "repel"),
    ("止める", "車を|バスを|時計を|息を|血を", "とめる", ""),
    ("止める", "仕事を|学校を|タバコを|煙草を|酒を", "やめる", ""),
    ("空く", "お腹が|腹が|おなかが", "すく", "hungry"),
    ("空く", "席が|時間が|予定が", "あく", "vacant"),
    ("掛ける", "電話を", "かける", "call"),
    ("掛ける", "眼鏡を|メガネを", "かける", "glasses"),
    ("掛ける", "時間を|金を|お金を", "かける", "to spend"),
    ("引く", "風邪を|かぜを", "ひく", "cold"),
    ("引く", "辞書を|辞典を", "ひく", "look up"),
    ("引く", "線を|直線を", "ひく", "line"),
    ("引く", "注意を|関心を|興味を|気を", "ひく", "attract"),
    ("聞く", "音楽を|曲を|歌を|ラジオを", "きく", "listen"),
    (
        "聞く",
        "理由を|名前を|道を|住所を|先生に|本人に",
        "きく",
        "to ask",
    ),
    ("見る", "面倒を|世話を", "みる", "look after"),
    ("見る", "映画を|テレビを|動画を", "みる", "watch"),
    ("撮る", "動画を|ビデオを|映画を", "とる", "record"),
    ("撮る", "写真を", "とる", "photograph"),
    ("入る", "部に|クラブに|会社に|チームに", "はいる", "to join"),
    ("乗る", "電車に|バスに|車に|飛行機に", "のる", "board"),
    ("食べる", "給料で|収入で", "たべる", "live on"),
    ("会う", "事故に|災難に|ひどい目に", "あう", "suffer"),
];

// Never change the highlighted span or discard alternatives. A reading cue
// applies only to that spelling, not other entries indexed by the same kana.
pub(crate) fn rank(text: &str, selection: &mut Selection) {
    let Some(first) = selection.matches.first() else {
        return;
    };
    let left: String = text.chars().take(selection.start).collect();
    let lemma = first.expression.clone();
    let matched = first.matched_text.clone();
    let Some((cue, reading, fragment)) = RULES
        .iter()
        .filter(|(word, ..)| *word == lemma)
        .flat_map(|(_, cues, reading, fragment)| {
            cues.split('|').map(move |c| (c, *reading, *fragment))
        })
        .filter(|(cue, ..)| left.ends_with(cue))
        .max_by_key(|(cue, ..)| cue.len())
    else {
        return;
    };
    let Some(idx) = selection
        .matches
        .iter()
        .position(|m| m.expression == lemma && m.matched_text == matched && m.reading == reading)
    else {
        return;
    };
    let entry = &mut selection.matches[idx];
    let sense = (!fragment.is_empty())
        .then(|| {
            entry
                .glosses
                .iter()
                .position(|g| g.to_ascii_lowercase().contains(fragment))
        })
        .flatten();
    if let Some(i) = sense {
        entry.glosses[..=i].rotate_right(1);
    }
    if sense.is_some()
        || selection
            .matches
            .iter()
            .any(|m| m.expression == lemma && m.matched_text == matched && m.reading != reading)
    {
        selection.matches[idx].context_cue = Some(cue.to_owned());
        selection.matches[..=idx].rotate_right(1);
    }
}

// For other verbs, use the first English noun gloss to find explicit usage
// examples in the verb senses. Only an unambiguous match can change the order.
pub(crate) async fn noun_hint(
    pool: &sqlx::SqlitePool,
    spans: &[crate::dictionary::morphology::Span],
    idx: usize,
    sel: &mut Selection,
) {
    let Some(m) = sel.matches.first_mut() else {
        return;
    };
    if m.context_cue.is_some()
        || m.glosses.len() < 2
        || idx < 2
        || spans[idx].pos != "動詞"
        || sel.start != spans[idx].start
    {
        return;
    }
    let noun = &spans[idx - 2];
    let particle = &spans[idx - 1];
    if noun.pos != "名詞"
        || noun.proper
        || particle.pos != "助詞"
        || particle.lemma != "を"
        || noun.end != particle.start
        || particle.end != sel.start
    {
        return;
    }
    let Ok(Some(gloss)) = sqlx::query_scalar::<_, String>(
        "SELECT json_extract(e.glosses,'$[0]') FROM dict_lookup_index i
         JOIN dict_entries e ON e.id=i.entry_id WHERE i.term=? AND e.expression=?
         AND (e.reading='' OR e.reading=?) ORDER BY e.score DESC,e.id LIMIT 1",
    )
    .bind(crate::dictionary::hiragana(&noun.lemma))
    .bind(&noun.lemma)
    .bind(&noun.reading)
    .fetch_optional(pool)
    .await
    else {
        return;
    };
    let Some(i) = unique_example(&gloss, &m.glosses) else {
        return;
    };
    m.glosses[..=i].rotate_right(1);
    m.context_cue = Some(format!("{}を", noun.parts.concat()));
}

fn unique_example(noun: &str, senses: &[String]) -> Option<usize> {
    let key = noun.split([';', '(']).next()?.trim().to_ascii_lowercase();
    if key.len() < 4 || !key.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let plural = format!("{key}s");
    let mut hits = senses.iter().enumerate().filter(|(_, g)| {
        g.split('(')
            .skip(1)
            .filter_map(|s| s.split_once(')'))
            .any(|(example, _)| {
                example
                    .split(|c: char| !c.is_ascii_alphabetic())
                    .any(|w| w.eq_ignore_ascii_case(&key) || w.eq_ignore_ascii_case(&plural))
            })
    });
    let (idx, _) = hits.next()?;
    hits.next().is_none().then_some(idx)
}

#[test]
fn example_requires_one_whole_word_in_a_usage_note() {
    let senses = [
        "to discard".into(),
        "to draw (a card, tile)".into(),
        "to pay (cash)".into(),
    ];
    assert_eq!(unique_example("card (playing)", &senses), Some(1));
    assert_eq!(unique_example("cash", &senses), Some(2));
    assert_eq!(
        unique_example(
            "card",
            &["to draw (cards)".into(), "to play (cards)".into()]
        ),
        None
    );
    assert_eq!(
        unique_example("card", &["to discard (discard)".into()]),
        None
    );
}
