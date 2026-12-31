//! Anchor readings on literal kana. Consecutive kanji share one reading,
//! since a dictionary reading does not identify individual character boundaries.
use super::hiragana;

fn kanji(c: char) -> bool {
    matches!(c,'㐀'..='䶿'|'一'..='鿿'|'々'|'ヶ'|'〇'|'豈'..='﫿'|'\u{20000}'..='\u{323af}')
}

pub fn split(expression: &str, reading: &str) -> Vec<(String, String)> {
    let plain = || vec![(expression.to_owned(), String::new())];
    if reading.is_empty()
        || !expression.chars().any(kanji)
        || hiragana(expression) == hiragana(reading)
    {
        return plain();
    }
    let mut runs: Vec<(bool, String)> = vec![];
    for c in expression.chars() {
        match runs.last_mut() {
            Some((k, s)) if *k == kanji(c) => s.push(c),
            _ => runs.push((kanji(c), c.to_string())),
        }
    }
    let mut parts = vec![];
    let mut rest = hiragana(reading);
    for (i, (k, base)) in runs.iter().enumerate() {
        let n = if !k {
            let anchor = hiragana(base);
            if !rest.starts_with(&anchor) {
                return plain();
            }
            anchor.len()
        } else if let Some((_, next)) = runs.get(i + 1) {
            let anchor = hiragana(next);
            let Some(pos) = rest.char_indices().skip(1).map(|(p, _)| p).find(|&p| {
                if i + 2 == runs.len() {
                    rest[p..] == anchor
                } else {
                    rest[p..].starts_with(&anchor)
                }
            }) else {
                return plain();
            };
            pos
        } else {
            rest.len()
        };
        if n == 0 {
            return plain();
        }
        parts.push((
            base.clone(),
            if *k {
                rest[..n].to_string()
            } else {
                String::new()
            },
        ));
        rest.drain(..n);
    }
    if rest.is_empty() {
        parts
    } else {
        plain()
    }
}

#[test]
fn aligns_okurigana_and_compounds() {
    for (base, reading, expected) in [
        ("忘れる", "わすれる", "忘:わす|れる:"),
        ("取り戻す", "とりもどす", "取:と|り:|戻:もど|す:"),
        ("美少女", "びしょうじょ", "美少女:びしょうじょ"),
        ("アニメ", "あにめ", "アニメ:"),
        ("食べる", "たべる", "食:た|べる:"),
    ] {
        assert_eq!(
            split(base, reading)
                .into_iter()
                .map(|(b, r)| format!("{b}:{r}"))
                .collect::<Vec<_>>()
                .join("|"),
            expected
        );
    }
}
