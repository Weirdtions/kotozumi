//! Asakura (`asakura-seg`) supplements Sudachi.rs with rule-based deinflection.
//! Reverse conjugation graph. Each edge specifies both the incoming and
//! restored part of speech, so a godan ending cannot consume an ichidan stem.
use std::{collections::HashMap, sync::LazyLock};

#[derive(Clone, Debug)]
pub struct Candidate {
    pub term: String,
    pub pos: &'static str,
    pub chain: Vec<&'static str>,
}
struct Rule {
    replacement: String,
    from: &'static str,
    to: &'static str,
    reason: &'static str,
}
type Rules = HashMap<String, Vec<Rule>>;
static RULES: LazyLock<Rules> = LazyLock::new(|| {
    let mut rules = Rules::new();
    let mut add = |suffix: String, replacement: String, from, to, reason| {
        rules.entry(suffix).or_default().push(Rule {
            replacement,
            from,
            to,
            reason,
        });
    };
    // Dictionary, irrealis, continuative, conditional, volitional, te, class.
    for (base, a, i, e, o, te, pos) in [
        ("う", "わ", "い", "え", "おう", "って", "v5u"),
        ("く", "か", "き", "け", "こう", "いて", "v5k"),
        ("ぐ", "が", "ぎ", "げ", "ごう", "いで", "v5g"),
        ("す", "さ", "し", "せ", "そう", "して", "v5s"),
        ("つ", "た", "ち", "て", "とう", "って", "v5t"),
        ("ぬ", "な", "に", "ね", "のう", "んで", "v5n"),
        ("ぶ", "ば", "び", "べ", "ぼう", "んで", "v5b"),
        ("む", "ま", "み", "め", "もう", "んで", "v5m"),
        ("る", "ら", "り", "れ", "ろう", "って", "v5r"),
        ("る", "", "", "れ", "よう", "て", "v1"),
        ("する", "し", "し", "すれ", "しよう", "して", "vs"),
        ("来る", "来", "来", "来れ", "来よう", "来て", "vk"),
        ("くる", "こ", "き", "くれ", "こよう", "きて", "vk"),
    ] {
        for (s, from, why) in [
            ("ない", "adj-i", "negative"),
            ("ん", "", "negative"),
            ("ず", "", "negative"),
            ("なきゃ", "", "obligation"),
            ("なくちゃ", "", "obligation"),
            ("なければ", "", "negative conditional"),
            ("なくて", "", "negative te"),
            ("ないで", "", "negative te"),
        ] {
            add(format!("{a}{s}"), base.into(), from, pos, why);
        }
        for (s, from, why) in [
            ("ます", "", "polite"),
            ("ました", "", "polite past"),
            ("ません", "", "polite negative"),
            ("ませんでした", "", "polite negative past"),
            ("ましょう", "", "polite volitional"),
            ("たい", "adj-i", "desiderative"),
            ("そう", "", "appearance"),
            ("すぎる", "v1", "excess"),
        ] {
            add(format!("{i}{s}"), base.into(), from, pos, why);
        }
        add(o.into(), base.into(), "", pos, "volitional");
        add(format!("{e}ば"), base.into(), "", pos, "conditional");
        let (imp, passive, causative) = match pos {
            "v1" => ("ろ", "られる", "させる"),
            "vs" => ("しろ", "される", "させる"),
            "vk" if base == "来る" => ("来い", "来られる", "来させる"),
            "vk" => ("こい", "こられる", "こさせる"),
            _ => {
                add(format!("{e}る"), base.into(), "v1", pos, "potential");
                if pos != "v5s" {
                    add(
                        format!("{a}される"),
                        base.into(),
                        "v1",
                        pos,
                        "causative passive",
                    );
                }
                add(format!("{a}れる"), base.into(), "v1", pos, "passive");
                add(format!("{a}せる"), base.into(), "v1", pos, "causative");
                (e, "", "")
            }
        };
        add(imp.into(), base.into(), "", pos, "imperative");
        if !passive.is_empty() {
            add(
                passive.into(),
                base.into(),
                "v1",
                pos,
                "passive / potential",
            );
            add(causative.into(), base.into(), "v1", pos, "causative");
        }
        let past = format!(
            "{}{}",
            &te[..te.len() - 3],
            if te.ends_with('で') { "だ" } else { "た" }
        );
        add(te.into(), base.into(), "te", pos, "te");
        add(past.clone(), base.into(), "past", pos, "past");
        add(format!("{past}ら"), base.into(), "", pos, "conditional");
    }
    for root in ["行", "い"] {
        for (suffix, from, why) in [
            ("った", "past", "past"),
            ("って", "te", "te"),
            ("ったら", "", "conditional"),
        ] {
            add(
                format!("{root}{suffix}"),
                format!("{root}く"),
                from,
                "v5k",
                why,
            );
        }
    }
    for (end, base, from, to, why) in [
        ("ている", "て", "v1", "te", "progressive"),
        ("でいる", "で", "v1", "te", "progressive"),
        ("てる", "て", "v1", "te", "progressive"),
        ("でる", "で", "v1", "te", "progressive"),
        ("ちゃう", "て", "v5u", "te", "completion"),
        ("じゃう", "で", "v5u", "te", "completion"),
        ("てしまう", "て", "v5u", "te", "completion"),
        ("でしまう", "で", "v5u", "te", "completion"),
        ("とく", "て", "v5k", "te", "preparatory"),
        ("どく", "で", "v5k", "te", "preparatory"),
        ("ておく", "て", "v5k", "te", "preparatory"),
        ("でおく", "で", "v5k", "te", "preparatory"),
        ("じゃない", "", "adj-i", "nominal", "negative copula"),
        ("じゃねえ", "", "", "nominal", "negative copula"),
        ("じゃねぇ", "", "", "nominal", "negative copula"),
        ("する", "", "vs", "vs", "suru compound"),
        ("できる", "する", "v1", "vs", "potential"),
        ("せず", "する", "", "vs", "negative"),
        ("せん", "する", "", "vs", "negative"),
        ("せよ", "する", "", "vs", "imperative"),
        ("れる", "る", "v1", "v1", "potential"),
        ("く", "い", "", "adj-i", "adverbial"),
        ("くて", "い", "", "adj-i", "te"),
        ("くない", "い", "adj-i", "adj-i", "negative"),
        ("かった", "い", "", "adj-i", "past"),
        ("ければ", "い", "", "adj-i", "conditional"),
        ("かったら", "い", "", "adj-i", "conditional"),
        ("さ", "い", "", "adj-i", "nominal"),
        ("み", "い", "", "adj-i", "nominal"),
        ("そう", "い", "", "adj-i", "appearance"),
        ("すぎる", "い", "v1", "adj-i", "excess"),
    ] {
        add(end.into(), base.into(), from, to, why);
    }
    for (e, a) in [
        ("べ", "ば"),
        ("げ", "ご"),
        ("け", "か"),
        ("れ", "ら"),
        ("せ", "さ"),
        ("め", "ま"),
        ("ね", "な"),
        ("て", "た"),
        ("ぜ", "ざ"),
        ("え", "わ"),
    ] {
        for tail in ["え", "ぇ"] {
            add(
                format!("{e}{tail}"),
                format!("{a}い"),
                "",
                "adj-i",
                "colloquial",
            );
        }
    }
    rules
});

pub fn candidates(term: &str) -> Vec<Candidate> {
    let mut out = vec![Candidate {
        term: term.into(),
        pos: "",
        chain: vec![],
    }];
    // Candidate lists are short and bounded. Reuse the output as the set
    // instead of allocating a hash table and copying every restored string.

    let mut cursor = 0;
    while cursor < out.len() && out.len() < 128 {
        let c = out[cursor].clone();
        cursor += 1;
        if c.chain.len() >= 7 {
            continue;
        }
        for (idx, _) in c.term.char_indices() {
            let Some(rules) = RULES.get(&c.term[idx..]) else {
                continue;
            };
            for rule in rules {
                if !c.pos.is_empty() && c.pos != rule.from {
                    continue;
                }
                let term = format!("{}{}", &c.term[..idx], rule.replacement);
                if term.is_empty()
                    || (idx == 0 && rule.to == "v1" && term == "る")
                    || out[1..].iter().any(|v| v.pos == rule.to && v.term == term)
                {
                    continue;
                }
                let mut chain = c.chain.clone();
                chain.push(rule.reason);
                out.push(Candidate {
                    term,
                    pos: rule.to,
                    chain,
                });
            }
        }
    }
    out
}
pub fn compatible(pos: &str, tags: &[String]) -> bool {
    if pos.starts_with("v5") && tags.iter().any(|t| t.starts_with("v5") && t.len() > 2) {
        return tags.iter().any(|t| t.starts_with(pos));
    }
    pos.is_empty()
        || tags.iter().any(|tag| match pos {
            "nominal" => tag.starts_with('n') || tag == "adj-na",
            "te" | "past" => false,
            _ => tag.starts_with(pos) || (pos.starts_with("v5") && tag == "v5"),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reverses_conjugations() {
        for (text, base, pos) in [
            ("食べさせられなかった", "食べる", "v1"),
            ("行っちゃった", "行く", "v5k"),
            ("見とく", "見る", "v1"),
            ("やべえ", "やばい", "adj-i"),
            ("すげぇ", "すごい", "adj-i"),
            ("知らなかった", "知る", "v5r"),
            ("していました", "する", "vs"),
            ("来ません", "来る", "vk"),
            ("こなかった", "くる", "vk"),
            ("読んじゃった", "読む", "v5m"),
            ("遊んでる", "遊ぶ", "v5b"),
            ("泳いだ", "泳ぐ", "v5g"),
            ("買わず", "買う", "v5u"),
            ("死んだ", "死ぬ", "v5n"),
            ("書ける", "書く", "v5k"),
            ("話そう", "話す", "v5s"),
            ("待たなきゃ", "待つ", "v5t"),
            ("高くなかった", "高い", "adj-i"),
            ("食べたかった", "食べる", "v1"),
            ("可愛すぎた", "可愛い", "adj-i"),
            ("読まされました", "読む", "v5m"),
            ("飲んどく", "飲む", "v5m"),
            ("飲ませられなかった", "飲む", "v5m"),
            ("食べられませんでした", "食べる", "v1"),
            ("来させた", "来る", "vk"),
            ("勉強しました", "勉強", "vs"),
            ("しなかった", "する", "vs"),
            ("書こう", "書く", "v5k"),
            ("食べれば", "食べる", "v1"),
            ("読んだら", "読む", "v5m"),
            ("見ろ", "見る", "v1"),
            ("食べそう", "食べる", "v1"),
            ("行かなくちゃ", "行く", "v5k"),
            ("学生じゃねえ", "学生", "nominal"),
        ] {
            assert!(
                candidates(text)
                    .iter()
                    .any(|c| c.term == base && c.pos == pos),
                "{text}"
            );
        }
        assert!(!compatible("v1", &["v5r".into(), "n".into()]));
    }
}
