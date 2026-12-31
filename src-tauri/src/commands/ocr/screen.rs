//! Geometry and sparse OCR are independent from the OS input and display backends.
pub(super) mod nagato_ocr;
use super::{tesseract, AppHandle, AppState, Duration, Manager, Path};
use crate::dictionary::vocabulary::unknown;
use crate::{
    dictionary::lookup::{at_cursor, DictionaryMatch},
    platform::overlay::{self, Card, Pointer},
};
use image::{DynamicImage, GrayImage};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

#[derive(Default)]
pub(super) struct Cache {
    frame: Mutex<Option<Arc<Frame>>>,
    changed: tokio::sync::Notify,
    visible: AtomicBool,
}
impl Cache {
    pub(super) fn showing(&self) -> bool {
        self.visible.load(Ordering::Relaxed)
    }
    pub(super) fn update(&self, frame: Frame) {
        *self.frame.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(frame));
        self.changed.notify_one();
    }
    pub(super) fn clear(&self) {
        self.frame.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.changed.notify_one();
    }
    fn hit(&self, session: i64, ptr: &Pointer) -> Option<(Line, usize, [u32; 2])> {
        let guard = self.frame.lock().ok()?;
        let f = guard.as_ref()?;
        if session != f.session || ptr.window != f.window {
            return None;
        }
        let (line, index) = f.locate(ptr.relative)?;
        Some((line.clone(), index, [f.width, f.height]))
    }
}

#[derive(Default, Debug, Clone)]
struct Line {
    centers: Vec<u32>,
    vertical: bool,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    text: String,
    confidence: f32,
    words: u32,
}
impl Line {
    fn japanese(&self) -> bool {
        self.text
            .chars()
            .any(|c| matches!(c,'ぁ'..='ゖ'|'ァ'..='ヺ'|'一'..='鿿'|'々'))
    }
    fn valid(&self) -> bool {
        self.words > 0
            && self.w > 0
            && self.h > 0
            && self.confidence / self.words as f32 >= 60.
            && self.japanese()
            && self.text.chars().all(|c| {
                !matches!(c, '/' | '\\' | '|' | '_' | '~')
                    || (c == '/' && !self.centers.is_empty() && self.words >= 2)
            })
    }
    fn center(&self) -> u32 {
        self.y + self.h / 2
    }
}

pub(super) struct Frame {
    session: i64,
    window: String,
    width: u32,
    height: u32,
    lines: Vec<Line>,
}

fn lines(tsv: &str) -> Vec<Line> {
    let mut blocks = Vec::new();
    for row in tsv.lines() {
        let f: Vec<_> = row.splitn(12, '\t').collect();
        if f.len() != 12 {
            continue;
        }
        match f[0] {
            "4" => blocks.push(Line {
                x: f[6].parse().unwrap_or_default(),
                y: f[7].parse().unwrap_or_default(),
                w: f[8].parse().unwrap_or_default(),
                h: f[9].parse().unwrap_or_default(),
                ..Default::default()
            }),
            "5" => {
                if let Some(block) = blocks.last_mut() {
                    block.text.push_str(f[11].trim());
                    block.confidence += f[10].parse::<f32>().unwrap_or_default();
                    block.words += 1;
                }
            }
            _ => {}
        }
    }
    blocks.retain(Line::valid);
    blocks.sort_by_key(|l| l.center());
    let mut merged: Vec<Line> = vec![];
    for mut line in blocks {
        if let Some(prev) = merged.iter_mut().find(|p| {
            p.center().abs_diff(line.center()) < p.h.min(line.h) / 2
                && p.x <= line.x + line.w + p.h
                && line.x <= p.x + p.w + line.h
        }) {
            if prev.x > line.x {
                std::mem::swap(prev, &mut line)
            }
            prev.w = (line.x + line.w).max(prev.x + prev.w) - prev.x;
            prev.text.push_str(&line.text);
        } else {
            merged.push(line)
        }
    }
    merged
}

impl Frame {
    pub(super) fn dialogue(&self, top: u32, bottom: u32) -> String {
        self.lines
            .iter()
            .filter(|l| {
                let y = l.center() * 100;
                y >= self.height * top
                    && y < self.height * bottom
                    && (l.text.chars().count() >= 2
                        || l.confidence >= 85.
                        || (!l.centers.is_empty() && l.confidence >= 78.))
            })
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
    #[cfg(test)]
    fn hit(&self, p: [f64; 2]) -> Option<(String, usize)> {
        self.locate(p).map(|(l, i)| (l.text.clone(), i))
    }
    fn locate(&self, [x, y]: [f64; 2]) -> Option<(&Line, usize)> {
        if !(0.0..1.).contains(&x) || !(0.0..1.).contains(&y) {
            return None;
        }
        let x = (x * self.width as f64) as u32;
        let y = (y * self.height as f64) as u32;
        let l = self.lines.iter().find(|l| {
            x >= l.x
                && x < l.x + l.w
                && y >= l.y.saturating_sub((l.h / 5).max(4))
                && y <= l.y + l.h + (l.h / 5).max(4)
        })?;
        let axis = if l.vertical {
            y.saturating_sub(l.y)
        } else {
            x - l.x
        };
        if let Some((index, _)) = l
            .centers
            .iter()
            .enumerate()
            .min_by_key(|(_, p)| p.abs_diff(axis))
        {
            return Some((l, index));
        }
        // Japanese dialogue uses full-width glyphs. TSV word boxes may overlap.
        Some((
            l,
            (x - l.x) as usize * l.text.chars().count() / l.w as usize,
        ))
    }
}

pub(super) fn mask(img: DynamicImage) -> GrayImage {
    let mut g = img.into_luma8();
    // Keep the brightest glyphs on painted backgrounds. Reverse polarity on
    // light pages and adapt the cutoff if a game uses off-white dialogue.
    let mut hist = [0usize; 256];
    for &v in g.as_raw().iter().step_by(8) {
        hist[v as usize] += 1;
    }
    let light_page = hist[200..].iter().sum::<usize>() > g.as_raw().len() / 16;
    let peak = hist
        .iter()
        .rposition(|&n| n > g.as_raw().len() / 32000)
        .unwrap_or(255);
    let flat = hist.iter().take(90).max().copied().unwrap_or(0) > g.as_raw().len() / 12;
    let cutoff = if flat {
        128
    } else {
        peak.saturating_sub(2).max(105) as u8
    };
    for v in g.as_mut() {
        let ink = if light_page { *v < 108 } else { *v >= cutoff };
        *v = if ink { 0 } else { 255 };
    }
    g
}
// On flat dialogue pages isolated ink bands correspond to individual lines.
// Compare vertical stroke overlap at several slopes before shifting row pixels.
fn straighten(g: &mut GrayImage) -> bool {
    let width = g.width() as usize;
    if width < 128 {
        return false;
    }
    let mut start = None;
    let mut lines = 0;
    let mut italic = 0;
    let mut bands = vec![];
    for (i, row) in g.as_raw().chunks_exact(width).enumerate() {
        if row.contains(&0) {
            start.get_or_insert(i);
        } else if let Some(y) = start.take() {
            bands.push((y, i));
        }
    }
    for (top, end) in bands {
        let height = end - top;
        if !(15..=120).contains(&height) {
            continue;
        }
        let dy = (height * 2 / 9).max(4);
        let shift = (dy * 36 + 50) / 100;
        let mut score = [0usize; 3];
        for y in top..end - dy {
            let row = &g.as_raw()[y * width..(y + 1) * width];
            let below = &g.as_raw()[(y + dy) * width..(y + dy + 1) * width];
            for x in shift * 2..width {
                if row[x] == 0 {
                    for (i, d) in [0, shift, shift * 2].into_iter().enumerate() {
                        score[i] += usize::from(below[x - d] == 0);
                    }
                }
            }
        }
        if score[0] < 80 {
            continue;
        }
        lines += 1;
        if score[1] * 100 > score[0] * 105 && score[1] > score[2] {
            italic += 1;
            for y in top..end {
                let delta = (((top + end - 1) as f64 * 0.5 - y as f64) * 0.36).round() as isize;
                let row = &mut g.as_mut()[y * width..(y + 1) * width];
                if delta > 0 {
                    row.rotate_left(delta as usize);
                    row[width - delta as usize..].fill(255);
                } else {
                    row.rotate_right(delta.unsigned_abs());
                    row[..delta.unsigned_abs()].fill(255);
                }
            }
        }
    }
    lines >= 3 || italic > 0
}

pub(super) async fn analyze(
    dir: &Path,
    img: &GrayImage,
    window: String,
    session: i64,
) -> Result<Frame, String> {
    let (width, height) = img.dimensions();
    let mut pgm = format!("P5\n{width} {height}\n255\n").into_bytes();
    let mut prepared = img.clone();
    let layout = if straighten(&mut prepared) { "6" } else { "11" };
    pgm.extend_from_slice(prepared.as_raw());
    let raw = tokio::time::timeout(
        Duration::from_secs(10),
        tesseract(dir, pgm, &["--psm", layout, "-c", "tessedit_create_tsv=1"]),
    )
    .await
    .map_err(|_| "timeout")??;
    Ok(Frame {
        session,
        window,
        width,
        height,
        lines: lines(&raw),
    })
}

#[cfg(test)]
async fn word(pool: &sqlx::SqlitePool, text: &str, at: usize) -> Option<DictionaryMatch> {
    at_cursor(pool, text, at)
        .await
        .ok()?
        .matches
        .into_iter()
        .next()
}
fn card(m: DictionaryMatch, at: [i32; 2]) -> Card {
    let rank = |n: Option<i64>| n.map(|v| format!("#{v}")).unwrap_or_else(|| "—".into());
    let heading = m.ruby;
    let detail = format!(
        "Jiten  VN {}  ·  Global {}  ·  {}",
        rank(m.jiten_vn_rank),
        rank(m.jiten_global_rank),
        match m.known_state.as_str() {
            "young" => "Young",
            "mature" => "Mature",
            "mastered" => "Mastered",
            "blacklisted" => "Ignored",
            _ => "New",
        }
    );
    let mut body: String = m
        .glosses
        .iter()
        .take(5)
        .enumerate()
        .map(|(i, g)| format!("{}.  {}", i + 1, g))
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(380)
        .collect();
    if !m.morphemes.is_empty() || !m.deinflection_chain.is_empty() {
        let form = if m.morphemes.is_empty() {
            m.matched_text
        } else {
            m.morphemes.join(" + ")
        };
        let chain = m.deinflection_chain.join(" ← ");
        let label = if chain.is_empty() {
            form
        } else {
            format!("{form} · {chain}")
        };
        body = format!("{label}\n{body}");
    }
    if let Some(cue) = m.context_cue {
        body = format!("Haruhi · {cue}…\n{body}");
    }
    Card {
        marks: vec![],
        at,
        heading,
        detail,
        body,
    }
}
impl Line {
    fn mark(
        &self,
        bounds: [i32; 4],
        dims: [u32; 2],
        start: usize,
        end: usize,
        selected: bool,
    ) -> overlay::Mark {
        let [ox, oy, w, h] = bounds;
        let length = if self.vertical { self.h } else { self.w };
        let edge = |i: usize| match i {
            0 => 0,
            _ if self.centers.is_empty() => length * i as u32 / self.text.chars().count() as u32,
            _ if i >= self.centers.len() => length,
            _ => self.centers[i - 1].midpoint(self.centers[i]),
        };
        let a = edge(start);
        let n = edge(end).saturating_sub(a);
        let (x, y, r, b) = if self.vertical {
            (self.x, self.y + a, self.w, n)
        } else {
            (self.x + a, self.y, n, self.h)
        };
        let sx = |v: u32| (v as f64 * w as f64 / dims[0] as f64).round() as i32;
        let sy = |v: u32| (v as f64 * h as f64 / dims[1] as f64).round() as i32;
        let mut rect = [ox + sx(x), oy + sy(y), sx(r).max(1), sy(b).max(1)];
        if !selected {
            let axis = usize::from(!self.vertical);
            rect[axis] += rect[axis + 2];
            rect[axis + 2] = 2;
        }
        overlay::Mark { rect, selected }
    }
}

type Ranges = Vec<(usize, usize)>;
struct Annotated {
    frame: Arc<Frame>,
    ranges: Vec<Ranges>,
}

impl Annotated {
    fn marks(&self, session: i64, ptr: &Pointer) -> Vec<overlay::Mark> {
        let f = &self.frame;
        if session != f.session || ptr.window != f.window {
            return vec![];
        }
        let dims = [f.width, f.height];
        f.lines
            .iter()
            .zip(&self.ranges)
            .flat_map(|(line, ranges)| {
                ranges
                    .iter()
                    .map(move |&(a, b)| line.mark(ptr.bounds, dims, a, b, false))
            })
            .collect()
    }
}

// Keep vocabulary work off the modifier polling loop. Reuse unchanged lines
// on animated backgrounds and invalidate them on vocabulary updates.
async fn annotate(app: AppHandle, tx: tokio::sync::watch::Sender<Option<Annotated>>) {
    use tauri::Listener;
    let st = app.state::<AppState>();
    let cache = &st.ocr.1;
    let invalidated = Arc::new(tokio::sync::Notify::new());
    let wake = invalidated.clone();
    app.listen("known-words-changed", move |_| wake.notify_one());
    let mut last = std::collections::HashMap::<String, Ranges>::new();
    loop {
        tokio::select! {
            _=cache.changed.notified()=>{},
            _=invalidated.notified()=>last.clear(),
            _=tx.closed()=>break,
        }
        let current = cache
            .frame
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let Some(frame) = current else {
            last.clear();
            tx.send_replace(None);
            continue;
        };
        let mut ranges = vec![];
        let mut next = std::collections::HashMap::new();
        for line in &frame.lines {
            let words = if let Some(saved) = last.get(&line.text) {
                saved.clone()
            } else {
                unknown(st.repo.pool(), &line.text)
                    .await
                    .unwrap_or_default()
            };
            next.insert(line.text.clone(), words.clone());
            ranges.push(words);
        }
        last = next;
        if cache
            .frame
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|f| Arc::ptr_eq(f, &frame))
        {
            tx.send_replace(Some(Annotated { frame, ranges }));
        }
    }
}

pub(super) async fn hover(app: AppHandle) {
    use crate::{
        commands::dictionary::{save_example, set_word_known_state},
        dictionary::vocabulary::Level,
    };
    let st = app.state::<AppState>();
    let cache = &st.ocr.1;
    let (tx, mut annotations) = tokio::sync::watch::channel(None);
    tauri::async_runtime::spawn(annotate(app.clone(), tx));
    let mut painted = Vec::new();
    let mut viewport = None;
    let mut previous = None;
    let mut down = [false; 2];
    loop {
        tokio::time::sleep(Duration::from_millis(30)).await;
        let job = *st.ocr.0.borrow();
        let mut hit = None;
        let mut active = None;
        if let Some(j) = job.filter(|j| st.telemetry.snapshot().session_id == Some(j.session)) {
            if let Some(ptr) = overlay::pointer(j.options.key).await {
                active = Some((j.session, ptr));
            }
        }
        let view = active
            .as_ref()
            .map(|(session, ptr)| (*session, ptr.window.clone(), ptr.bounds));
        if view != viewport || annotations.has_changed().unwrap_or(false) {
            viewport = view;
            let marks = match (active.as_ref(), &*annotations.borrow_and_update()) {
                (Some((session, ptr)), Some(data)) => data.marks(*session, ptr),
                _ => vec![],
            };
            if marks != painted {
                painted.clone_from(&marks);
                let _ = app.run_on_main_thread(move || overlay::underlines(marks));
            }
        }
        if let Some((session, ptr)) = active.filter(|(_, p)| p.lookup) {
            if let Some((line, i, dims)) = cache.hit(session, &ptr) {
                hit = Some((session, line, i, dims, ptr));
            }
        }
        let key = hit
            .as_ref()
            .map(|(session, l, i, _, p)| (*session, l.text.clone(), l.x, l.y, *i, p.bounds));
        let keys = hit.as_ref().map(|t| t.4.actions).unwrap_or_default();
        let action = if key == previous && cache.showing() {
            (0..2).find(|&i| keys[i] && !down[i])
        } else {
            None
        };
        down = keys;
        if key == previous && action.is_none() {
            continue;
        }
        previous = key;
        let mut popup = None;
        if let Some((_, line, i, dims, ptr)) = hit {
            if let Ok(sel) = at_cursor(st.repo.pool(), &line.text, i).await {
                if let Some(mut m) = sel.matches.into_iter().next() {
                    let start = sel.start;
                    let end = start + m.match_len;
                    let feedback = match action {
                        Some(0) => match set_word_known_state(
                            app.clone(),
                            app.state(),
                            m.expression.clone(),
                            m.reading.clone(),
                            Level::Mastered,
                        )
                        .await
                        {
                            Ok(()) => {
                                m.known_state = "mastered".into();
                                "✓ Mastered"
                            }
                            Err(_) => "Update failed",
                        },
                        Some(_) => match save_example(&app, &m, &line.text, start).await {
                            Ok(()) => "✓ Saved in Reader",
                            Err(_) => "Save failed",
                        },
                        None => "K · Mastered    B · Save for mining",
                    };
                    let mut c = card(m, ptr.desktop);
                    c.detail.push_str(&format!("   |   {feedback}"));
                    c.marks.push(line.mark(ptr.bounds, dims, start, end, true));
                    popup = Some(c);
                }
            }
        }
        cache.visible.store(popup.is_some(), Ordering::Relaxed);
        let _ = app.run_on_main_thread(move || overlay::display(popup));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn underlines_cover_all_lines_without_a_modifier_and_follow_focus() {
        let lines = [20, 80]
            .into_iter()
            .map(|y| Line {
                x: 5,
                y,
                w: 60,
                h: 12,
                text: "日本語".into(),
                ..Default::default()
            })
            .collect();
        let data = Annotated {
            frame: Arc::new(Frame {
                window: "game".into(),
                session: 1,
                width: 100,
                height: 100,
                lines,
            }),
            ranges: vec![vec![(0, 3)], vec![(0, 2)]],
        };
        let mut ptr = Pointer {
            window: "game".into(),
            lookup: false,
            bounds: [10, 0, 100, 100],
            actions: [false; 2],
            relative: [0.; 2],
            desktop: [0; 2],
        };
        let marks = data.marks(1, &ptr);
        assert_eq!(marks.len(), 2);
        assert_eq!(marks[0].rect, [15, 32, 60, 2]);
        assert_eq!(marks[1].rect, [15, 92, 40, 2]);
        ptr.lookup = true;
        assert_eq!(data.marks(1, &ptr), marks);
        assert!(data.marks(2, &ptr).is_empty());
        ptr.window = "other".into();
        assert!(data.marks(1, &ptr).is_empty());
    }

    #[test]
    fn highlights_follow_scaled_glyphs_on_both_axes() {
        let mut line = Line {
            centers: vec![10, 30, 50],
            w: 60,
            h: 20,
            x: 10,
            y: 20,
            ..Default::default()
        };
        let bounds = [-100, 50, 200, 200];
        let dims = [100, 100];
        assert_eq!(line.mark(bounds, dims, 1, 3, true).rect, [-40, 90, 80, 40]);
        assert_eq!(line.mark(bounds, dims, 0, 1, false).rect, [-80, 130, 40, 2]);
        line.vertical = true;
        line.w = 20;
        line.h = 60;
        assert_eq!(line.mark(bounds, dims, 1, 3, false).rect, [-40, 130, 2, 80]);
    }

    #[tokio::test]
    async fn underlines_use_local_vocabulary_then_respect_synced_and_manual_states() {
        use crate::dictionary::vocabulary::{merge, Level, Word};
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::db::connect(&dir.path().join("marks.db"))
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO jiten_frequencies(word,reading,vn_rank) VALUES('忘れる','わすれる',123)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let text = "忘れたの？";
        assert!(!crate::dictionary::vocabulary::jiten_synced(&pool)
            .await
            .unwrap());
        assert_eq!(unknown(&pool, text).await.unwrap(), vec![(0, 3)]);
        merge(&pool, vec![], "jiten").await.unwrap();
        assert!(crate::dictionary::vocabulary::jiten_synced(&pool)
            .await
            .unwrap());
        sqlx::query("INSERT INTO jiten_frequencies(word,reading,vn_rank) VALUES('誰','だれ',321)")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(unknown(&pool, "誰？").await.unwrap(), vec![(0, 1)]);
        merge(
            &pool,
            vec![Word("誰".into(), String::new(), Level::Young)],
            "jiten",
        )
        .await
        .unwrap();
        assert!(unknown(&pool, "誰？").await.unwrap().is_empty());
        assert_eq!(unknown(&pool, text).await.unwrap(), vec![(0, 3)]);
        merge(
            &pool,
            vec![Word("忘れる".into(), "わすれる".into(), Level::Mastered)],
            "manual",
        )
        .await
        .unwrap();
        assert!(unknown(&pool, text).await.unwrap().is_empty());
    }

    #[test]
    fn distinguishes_text_polarities() {
        for (bg, fg) in [(245, 0), (20, 220), (5, 255)] {
            let mut img = GrayImage::from_pixel(100, 100, image::Luma([bg]));
            img.as_mut()[..800].fill(fg);
            let result = mask(DynamicImage::ImageLuma8(img));
            assert_eq!((result.as_raw()[0], result.as_raw()[9900]), (0, 255));
        }
    }
    #[test]
    fn rejects_noise_and_merges_nearby_blocks() {
        let mut tsv = String::new();
        for (x, t, c) in [
            (10, "忘れ", 95),
            (50, "たの", 92),
            (100, "/ナ|", 96),
            (145, "に", 8),
        ] {
            tsv.push_str(&format!("4\t1\t1\t1\t1\t0\t{x}\t20\t40\t20\t-1\t\n5\t1\t1\t1\t1\t1\t{x}\t20\t40\t20\t{c}\t{t}\n"));
        }
        let f = Frame {
            window: "a".into(),
            session: 1,
            width: 200,
            height: 100,
            lines: lines(&tsv),
        };
        assert_eq!(f.dialogue(0, 100), "忘れたの");
        assert_eq!(f.dialogue(75, 90), "");
        assert_eq!(f.hit([0.22, 0.3]), Some(("忘れたの".into(), 1)));
        assert!(f.hit([0.9, 0.3]).is_none());
    }
    #[tokio::test]
    async fn italic_page_fixture() {
        let Ok(path) = std::env::var("KOTO_PAGE") else {
            return;
        };
        let dir = std::env::var("KOTO_OCR_DATA").unwrap();
        let img = mask(image::open(path).unwrap());
        let f = analyze(Path::new(&dir), &img, "game".into(), 1)
            .await
            .unwrap();
        let text = f.dialogue(0, 100);
        println!("{text}");
        for token in [
            "第二章",
            "ドキドキ大冒険",
            "二次元の美少女",
            "マンドラゴラ",
            "超越性",
            "魔王",
            "昇華",
            "NPC",
        ] {
            assert!(text.contains(token), "{token}");
        }
        assert!(f.hit([500. / 1920., 530. / 1200.]).is_some());
    }
    #[tokio::test]
    async fn scene_fixture() {
        let Ok(path) = std::env::var("KOTO_SCENE") else {
            return;
        };
        let dir = std::env::var("KOTO_OCR_DATA").unwrap();
        let g = mask(image::open(path).unwrap());
        let f = analyze(Path::new(&dir), &g, "game".into(), 1)
            .await
            .unwrap();
        println!("{:?}", f.lines);
        assert_eq!(f.dialogue(75, 90), "リリスよ。もう忘れたの?");
        let (text, i) = f.hit([1025. / 1920., 960. / 1200.]).unwrap();
        assert_eq!(text.chars().nth(i), Some('忘'));
        let temp = tempfile::tempdir().unwrap();
        let pool = crate::db::connect(&temp.path().join("scene.db"))
            .await
            .unwrap();
        crate::dictionary::bundled::seed(&pool).await.unwrap();
        sqlx::query("INSERT INTO jiten_frequencies(word,reading,global_rank,vn_rank) VALUES('忘れる','わすれる',123,456)").execute(&pool).await.unwrap();
        let m = word(&pool, &text, i).await.unwrap();
        assert_eq!(m.expression, "忘れる");
        assert_eq!(m.jiten_vn_rank, Some(456));
        assert!(card(m, [0, 0]).detail.contains("#123"));
    }
}
