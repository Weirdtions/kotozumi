//! Miyuki (`miyuki-context`) handles contextual correction in Nagato.
//! Rerank spatially aligned OCR candidates without moving any glyph.
use super::Prediction;
use crate::dictionary::morphology::ocr_cost;

// Explicit mentions of a writing system disambiguate isolated homographs.
// Ordinary words and names must not undergo a blanket kana replacement.
fn script_hint(prefix: &str, current: char, next: Option<char>) -> Option<char> {
    if next.is_some_and(|c| {
        !matches!(
            c,
            'と' | '・' | '、' | '。' | '」' | '』' | '？' | '?' | '！' | '!' | ' '
        )
    }) {
        return None;
    }
    let pairs = [
        ('口', 'ロ'),
        ('力', 'カ'),
        ('夕', 'タ'),
        ('二', 'ニ'),
        ('八', 'ハ'),
        ('工', 'エ'),
        ('才', 'オ'),
    ];
    if prefix.ends_with("カタカナの") || prefix.ends_with("片仮名の") {
        pairs
            .iter()
            .find_map(|&(kanji, kana)| (kanji == current).then_some(kana))
    } else if prefix.ends_with("漢字の") {
        pairs
            .iter()
            .find_map(|&(kanji, kana)| (kana == current).then_some(kanji))
    } else {
        None
    }
}

pub(super) fn correct(
    kept: &mut [(u32, u32, char, f32)],
    candidates: &[Prediction],
    vertical: bool,
) {
    if kept.len() < 2 || kept.len() > 128 {
        return;
    }
    let surface: String = kept.iter().map(|g| g.2).collect();
    let contrasts_scripts = surface.contains("漢字の")
        && (surface.contains("カタカナの") || surface.contains("片仮名の"));
    let mut text = String::new();
    let mut quotes = Vec::new();
    let mut budget = 12;
    for i in 0..kept.len() {
        let (a, n, c, score) = kept[i];
        let next = kept.get(i + 1).map(|v| v.2);
        let nearby = || {
            candidates.iter().filter_map(|p| {
                let (b, m) = if vertical { (p.y, p.h) } else { (p.x, p.w) };
                let alt = char::from_u32(p.label as u32)?;
                (alt != c && (a + n / 2).abs_diff(b + m / 2) * 3 <= n.min(m))
                    .then_some((alt, p.score))
            })
        };
        let mut best = c;
        if let Some(hint) = script_hint(&text, c, next).filter(|_| contrasts_scripts) {
            best = hint;
        } else if matches!(c, '「' | '『') {
            quotes.push(if c == '「' { '」' } else { '』' });
        } else if matches!(c, '」' | '』') || (c == '.' && next.is_none()) {
            if let Some(close) = quotes.pop() {
                // With nested quotes the opening mark itself may be wrong.
                if quotes.is_empty()
                    && score < 0.7
                    && nearby().any(|(k, s)| k == close && s >= score * 0.3)
                {
                    best = close;
                }
            }
        } else if c == '十'
            && score < 0.7
            && next.is_some_and(|v| v.is_ascii_digit())
            && ["力", "率", "速度", "防御", "HP", "MP", "経験値"]
                .iter()
                .any(|key| text.ends_with(key))
            && kept[i + 1..]
                .iter()
                .find(|v| !v.2.is_ascii_digit())
                .is_some_and(|v| matches!(v.2, '%' | '％'))
        {
            best = '+';
        } else if matches!(c, '一'..='鿿') && score < 0.70 && budget > 0 {
            // A token must grow into a real dictionary word. Penalize
            // alternatives that the visual model considered less likely.
            let mut options = nearby()
                .filter(|(k, s)| matches!(k, '一'..='鿿') && *s >= score * 0.20)
                .take(4)
                .peekable();
            if options.peek().is_some() {
                let suffix = kept[i + 1..].iter().map(|v| v.2).collect::<String>();
                if let Some((base, span)) =
                    ocr_cost(&format!("{text}{c}{suffix}"), i).filter(|v| v.1 <= 1)
                {
                    let mut gain = 1500;
                    for (alt, prob) in options {
                        if budget == 0 {
                            break;
                        }
                        budget -= 1;
                        if let Some((cost, len)) = ocr_cost(&format!("{text}{alt}{suffix}"), i) {
                            let value = base - cost - ((score / prob).ln() * 1200.) as i32;
                            if len >= 2 && len > span && value > gain {
                                best = alt;
                                gain = value;
                            }
                        }
                    }
                }
            }
        }
        text.push(best);
        kept[i].2 = best;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rerank(text: &str, index: usize, alt: char, score: f32, prob: f32) -> String {
        let mut kept: Vec<_> = text
            .chars()
            .enumerate()
            .map(|(i, c)| (i as u32 * 20, 20, c, if i == index { score } else { 0.99 }))
            .collect();
        let p = Prediction {
            x: index as u32 * 20,
            y: 0,
            w: 20,
            h: 20,
            label: alt as i64,
            score: prob,
        };
        correct(&mut kept, &[p], false);
        kept.into_iter().map(|p| p.2).collect()
    }

    #[test]
    fn script_names_and_numeric_context_do_not_rewrite_ordinary_words() {
        assert_eq!(
            rerank("片仮名の力と漢字のカ。", 0, '犬', 0.9, 0.1),
            "片仮名のカと漢字の力。"
        );
        assert_eq!(rerank("防御十25%", 2, '士', 0.5, 0.3), "防御+25%");
        for text in [
            "出口と入口",
            "漢字のカタログ",
            "十年後",
            "体力十倍",
            "『彼は「誰？」と聞いた』",
        ] {
            assert_eq!(rerank(text, 0, '工', 0.99, 0.1), text);
        }
    }

    #[test]
    fn quote_needs_a_matching_visual_alternative() {
        assert_eq!(rerank("「「春』」", 3, '」', 0.5, 0.45), "「「春』」");
        assert_eq!(
            rerank("カタカナの力。", 5, 'カ', 0.95, 0.05),
            "カタカナの力。"
        );
        assert_eq!(rerank("『春」", 2, '』', 0.5, 0.45), "『春』");
        assert_eq!(rerank("『春」", 2, '口', 0.5, 0.45), "『春」");
    }

    #[test]
    fn lexical_repair_needs_weak_evidence_and_a_better_token() {
        assert_eq!(rerank("芸薇の花", 0, '薔', 0.4, 0.2), "薔薇の花");
        assert_eq!(rerank("芸薇の花", 0, '薔', 0.9, 0.2), "芸薇の花");
        assert_eq!(rerank("雨の日", 0, '南', 0.2, 0.1), "雨の日");
    }
}
