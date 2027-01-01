//! Geometric checks for horizontal OCR. All coordinates stay crop-relative.
type Glyph = (u32, u32, char, f32);

fn center(g: &Glyph) -> u32 {
    g.0 + g.1 / 2
}

fn japanese(c: char) -> bool {
    matches!(c,'ぁ'..='ゖ'|'ァ'..='ヺ'|'一'..='鿿'|'々')
}

fn pitch(line: &[Glyph], height: u32) -> u32 {
    let mut steps: Vec<_> = line
        .windows(2)
        .filter(|p| japanese(p[0].2) && japanese(p[1].2))
        .map(|p| center(&p[1]).saturating_sub(center(&p[0])))
        .filter(|d| d * 2 >= height && d * 2 <= height * 3)
        .collect();
    steps.sort_unstable();
    steps.get(steps.len() / 2).copied().unwrap_or(height).max(1)
}

pub(super) fn needs_review(line: &[Glyph], height: u32) -> bool {
    if line.len() < 2 {
        return false;
    }
    let step = pitch(line, height);
    height <= 16
        || line
            .iter()
            .any(|g| g.3 < 0.55 || matches!(g.2, '「' | '『' | '」' | '』'))
        || line
            .windows(2)
            .any(|pair| center(&pair[1]).saturating_sub(center(&pair[0])) * 3 > step * 5)
}

fn narrow(c: char) -> char {
    if ('！'..='～').contains(&c) {
        char::from_u32(c as u32 - 0xfee0).unwrap()
    } else {
        c
    }
}

/// Restore full-width Japanese punctuation. Infer Latin and digit width from
/// neighboring glyph advances rather than converting mixed text wholesale.
pub(super) fn typography(line: &mut [Glyph], height: u32) {
    if !line.iter().any(|g| japanese(g.2)) {
        return;
    }
    let step = pitch(line, height);
    let mut i = 0;
    while i < line.len() {
        let c = line[i].2;
        if c.is_ascii_alphanumeric() {
            let start = i;
            while i < line.len() && line[i].2.is_ascii_alphanumeric() {
                i += 1;
            }
            let left = start.saturating_sub(1);
            let right = i.min(line.len() - 1);
            let distance = center(&line[right]).saturating_sub(center(&line[left]));
            let expected = step * (right - left) as u32;
            // Spaces around a narrow glyph can mimic a full-width advance.
            let spaced = i - start == 1
                && start > 0
                && i < line.len()
                && line[start].1 * 3 < step * 2
                && line[start].0.saturating_sub(line[left].0 + line[left].1) * 5 > step
                && line[right].0.saturating_sub(line[start].0 + line[start].1) * 5 > step;
            if !spaced
                && line.len() >= 4
                && distance * 100 >= expected * 90
                && distance * 100 <= expected * 115
            {
                for glyph in &mut line[start..i] {
                    glyph.2 = char::from_u32(glyph.2 as u32 + 0xfee0).unwrap();
                }
            }
            continue;
        }
        if matches!(c, '?' | '!')
            && (i == 0 || !narrow(line[i - 1].2).is_ascii_alphanumeric())
            && line.get(i + 1).is_none_or(|g| !g.2.is_ascii_alphanumeric())
        {
            line[i].2 = char::from_u32(c as u32 + 0xfee0).unwrap();
        }
        i += 1;
    }
}

/// Require an exact prefix and suffix around one edit. A CTC prediction has
/// no box of its own, so only fill visible gaps between anchored neighbors.
pub(super) fn verify(line: &mut Vec<Glyph>, second: &[(char, f32)], width: u32, height: u32) {
    let n = line.len();
    if n < 2 || n.abs_diff(second.len()) > 1 {
        return;
    }
    let same = |a: &Glyph, b: &(char, f32)| narrow(a.2) == narrow(b.0);
    let i = line
        .iter()
        .zip(second)
        .take_while(|(a, b)| same(a, b))
        .count();
    if i == n && n == second.len() {
        return;
    }
    let step = pitch(line, height);
    if second.len() == n + 1 {
        let (c, p) = second[i];
        if p < 0.70
            || !line[i..]
                .iter()
                .zip(&second[i + 1..])
                .all(|(a, b)| same(a, b))
        {
            return;
        }
        let (start, end) = if i == 0 && matches!(c, '「' | '『') {
            (0, line[0].0)
        } else if i == n && matches!(c, '。' | '、' | '！' | '？' | '!' | '?' | '」' | '』') {
            (line[n - 1].0 + line[n - 1].1, width)
        } else if i > 0 && i < n && (japanese(c) || matches!(c, '、' | '。')) {
            (line[i - 1].0 + line[i - 1].1, line[i].0)
        } else {
            return;
        };
        if end > start && (i == n || (end - start) * 5 >= step) && end - start <= step * 2 {
            line.insert(i, (start, end - start, c, p));
        }
    } else if second.len() + 1 == n {
        if line[i].3 < 0.45
            && matches!(line[i].2, '・' | '.')
            && line[i + 1..]
                .iter()
                .zip(&second[i..])
                .all(|(a, b)| same(a, b))
        {
            line.remove(i);
        }
    } else {
        let (c, p) = second[i];
        let old = line[i].2;
        // Quote style must agree on both sides of an otherwise identical phrase.
        if let Some((close, replacement)) = match (old, c) {
            ('「', '『') => Some(('」', '』')),
            ('『', '「') => Some(('』', '」')),
            _ => None,
        } {
            if let Some(j) = (i + 1..n).find(|&j| line[j].2 == close) {
                if second[j].0 == replacement
                    && [i, j]
                        .iter()
                        .all(|&k| line[k].3 < 0.75 && second[k].1 > 0.95)
                    && (i + 1..n).all(|k| k == j || same(&line[k], &second[k]))
                {
                    for k in [i, j] {
                        (line[k].2, line[k].3) = second[k];
                    }
                }
            }
            return;
        }
        let tiny_kanji = height <= 16
            && n >= 5
            && [old, c].iter().all(|&x| matches!(x, '一'..='鿿'))
            && line[i].3 < 0.5
            && p >= 0.5
            && p > line[i].3 + 0.15;
        let weak = line[i].3 < 0.76 && (japanese(c) || matches!(c, '！' | '？' | '!' | '?'));
        let script = matches!(
            (old, c),
            ('タ', '夕') | ('夕', 'タ') | ('口', 'ロ') | ('ロ', '口')
        );
        if (tiny_kanji || ((weak || script) && p >= 0.8))
            && line[i + 1..]
                .iter()
                .zip(&second[i + 1..])
                .all(|(a, b)| same(a, b))
        {
            line[i].2 = c;
            line[i].3 = p;
        }
    }
}

/// Collapse a contained duplicate or a detector split on the same baseline.
/// Keep coordinates relative to the leftmost region for hit testing.
pub(super) fn join_fragments(lines: &mut Vec<super::Line>) {
    let mut i = 1;
    while i < lines.len() {
        let (a, b) = (&lines[i - 1], &lines[i]);
        let h = a.h.min(b.h);
        if a.vertical
            || b.vertical
            || a.center().abs_diff(b.center()) * 5 > h
            || a.h.abs_diff(b.h) * 3 > h
        {
            i += 1;
            continue;
        }
        if a.x > b.x {
            lines.swap(i - 1, i);
        }
        let (a, b) = (&lines[i - 1], &lines[i]);
        if b.x + b.w <= a.x + a.w + h / 5 && a.text.ends_with(&b.text) {
            lines.remove(i);
        } else if b.x >= a.x + a.w
            && b.x - a.x - a.w < h / 2
            && (a.w.min(b.w) <= 3 * h)
            && a.text.ends_with(japanese)
            && b.text.starts_with(japanese)
        {
            let b = lines.remove(i);
            let a = &mut lines[i - 1];
            let dx = b.x - a.x;
            a.centers.extend(b.centers.into_iter().map(|x| x + dx));
            a.w = dx + b.w;
            a.text.push_str(&b.text);
            a.words += b.words;
            a.confidence += b.confidence;
        } else {
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn glyphs(s: &str) -> Vec<Glyph> {
        s.chars()
            .enumerate()
            .map(|(i, c)| (i as u32 * 20, 18, c, 0.94))
            .collect()
    }
    fn text(line: &[Glyph]) -> String {
        line.iter().map(|g| g.2).collect()
    }
    fn second(s: &str) -> Vec<(char, f32)> {
        s.chars().map(|c| (c, 0.95)).collect()
    }

    #[test]
    fn restores_wide_type_only_in_japanese_context() {
        let mut symbols = glyphs("朝は8時?");
        typography(&mut symbols, 20);
        assert_eq!(text(&symbols), "朝は８時？");
        let mut narrow = glyphs("朝は8時!");
        narrow[2] = (40, 9, '8', 0.92);
        narrow[3].0 = 49;
        narrow[4].0 = 69;
        typography(&mut narrow, 20);
        assert_eq!(text(&narrow), "朝は8時！");
        let mut spaced = glyphs("朝は8時!");
        spaced[2] = (44, 10, '8', 0.92);
        typography(&mut spaced, 20);
        assert_eq!(text(&spaced), "朝は8時！");
        let mut latin = glyphs("Route 23?");
        typography(&mut latin, 20);
        assert_eq!(text(&latin), "Route 23?");
    }
    #[test]
    fn gap_requires_aligned_neighbors_and_preserves_centers() {
        let mut line = glyphs("あの駅前で");
        let original = line.clone();
        line.remove(2);
        verify(&mut line, &second("この駅前で"), 100, 20);
        assert_eq!(text(&line), "あの前で");
        verify(&mut line, &second("あの駅前で"), 100, 20);
        assert_eq!(text(&line), "あの駅前で");
        assert_eq!(line[3..], original[3..]);
        assert_eq!(center(&line[2]), 49);
        verify(&mut line, &second("あの駅の前で"), 100, 20);
        assert_eq!(text(&line), "あの駅前で");
    }
    #[test]
    fn joins_fragments_without_shifting_cursor_or_merging_rows() {
        let part = |x, y, text: &str| super::super::Line {
            x,
            y,
            text: text.to_string(),
            h: 20,
            w: 40,
            centers: vec![10, 30],
            words: 2,
            confidence: 180.,
            ..Default::default()
        };
        let mut lines = vec![
            part(30, 10, "朝の"),
            part(74, 11, "風景"),
            part(74, 11, "風景"),
            part(119, 40, "夜の"),
        ];
        join_fragments(&mut lines);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "朝の風景");
        assert_eq!(lines[0].centers, [10, 30, 54, 74]);
        assert_eq!(lines[0].w, 84);
        assert!(lines[0].valid());
    }

    #[test]
    fn both_quotes_need_independent_support() {
        let mut line = glyphs("「夢」だ");
        line[0].3 = 0.6;
        line[2].3 = 0.6;
        verify(
            &mut line,
            &[('『', 0.99), ('夢', 0.99), ('』', 0.8), ('だ', 0.99)],
            80,
            20,
        );
        assert_eq!(text(&line), "「夢」だ");
        verify(
            &mut line,
            &[('『', 0.99), ('夢', 0.99), ('』', 0.99), ('だ', 0.99)],
            80,
            20,
        );
        assert_eq!(text(&line), "『夢』だ");
    }

    #[test]
    fn terminal_mark_must_fit_inside_the_crop() {
        let mut line = glyphs("明日");
        verify(&mut line, &second("明日。"), 38, 20);
        assert_eq!(text(&line), "明日");
        verify(&mut line, &second("明日。"), 39, 20);
        assert_eq!(line[2], (38, 1, '。', 0.95));
    }
}
