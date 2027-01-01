//! nagato-ocr combines MeikiOCR, Sudachi and selective PP-OCRv6 verification. Keep one set of sessions
//! across frames, serialized off the async runtime to bound CPU and RAM.
mod context;
mod fusion;
mod paddle;
mod resample;
use super::{Frame, Line};
use image::{DynamicImage, RgbImage};
use ort::{session::Session, value::Tensor};
use std::sync::{Mutex, OnceLock};

pub(in crate::commands::ocr) fn engine_id() -> String {
    format!(
        "nagato-ocr-{}",
        include_str!("../../../../nagato-ocr.version").trim()
    )
}

struct Engine {
    detect: Session,
    horizontal: Session,
    vertical: Session,
    backup: Option<paddle::Reader>,
}

fn load(env: &ort::environment::Environment, data: &[u8]) -> ort::Result<Session> {
    Session::builder(env)?
        .with_intra_threads(3)?
        .with_intra_op_spinning(false)?
        .commit_from_memory(data)
}

impl Engine {
    fn new() -> ort::Result<Self> {
        tracing::info!(engine = %engine_id(), "Initializing local OCR");
        let env = ort::init().with_telemetry(false).build()?;
        Ok(Self {
            backup: paddle::Reader::new(&env)
                .map_err(|e| tracing::warn!(%e,"PaddleOCR unavailable"))
                .ok(),
            detect: load(
                &env,
                include_bytes!("../../../../resources/meiki/detect.onnx"),
            )?,
            horizontal: load(
                &env,
                include_bytes!("../../../../resources/meiki/horizontal.onnx"),
            )?,
            vertical: load(
                &env,
                include_bytes!("../../../../resources/meiki/vertical.onnx"),
            )?,
        })
    }
}

// The detector and recognizers consume normalized BGR planes, padded to the
// right and bottom. Target sizes map the boxes back to screenshot pixels.
fn infer(
    session: &mut Session,
    img: &RgbImage,
    [w, h]: [u32; 2],
    threshold: f32,
) -> ort::Result<Vec<Prediction>> {
    let scale = (w as f32 / img.width() as f32).min(h as f32 / img.height() as f32);
    let scaled = |n: u32| ((n as f32 * scale).round() as u32).max(1);
    let (rw, rh) = (scaled(img.width()), scaled(img.height()));
    let plane = (w * h) as usize;
    let mut input = vec![0f32; 3 * plane];
    if [w, h] == [960, 544] {
        resample::detector(img, rw as usize, rh as usize, w as usize, &mut input);
    } else {
        let filter = if img.height() <= 13 && h == 32 {
            image::imageops::FilterType::Lanczos3
        } else {
            image::imageops::FilterType::Triangle
        };
        let pixels = DynamicImage::ImageRgb8(img.clone())
            .resize_exact(rw, rh, filter)
            .into_rgb8();
        let (blue, rest) = input.split_at_mut(plane);
        let (green, red) = rest.split_at_mut(plane);
        for (y, row) in pixels.as_raw().chunks_exact(rw as usize * 3).enumerate() {
            let start = y * w as usize;
            let range = start..start + rw as usize;
            let b = &mut blue[range.clone()];
            let g = &mut green[range.clone()];
            let r = &mut red[range];
            for (i, &[rr, gg, bb]) in row.as_chunks::<3>().0.iter().enumerate() {
                b[i] = bb as f32 / 255.;
                g[i] = gg as f32 / 255.;
                r[i] = rr as f32 / 255.;
            }
        }
    }
    let images = Tensor::from_array(([1, 3, h as usize, w as usize], input))?;
    let target = Tensor::from_array((
        [1, 2],
        vec![
            (w as f32 / scale).round() as i64,
            (h as f32 / scale).round() as i64,
        ],
    ))?;
    let out = session.run(ort::inputs![images, target])?;
    let labels: Vec<i64> = match out[0].try_extract_tensor::<i32>() {
        Ok((_, values)) => values.iter().copied().map(i64::from).collect(),
        Err(_) => out[0].try_extract_tensor::<i64>()?.1.to_vec(),
    };
    let (_, boxes) = out[1].try_extract_tensor::<f32>()?;
    let (_, scores) = out[2].try_extract_tensor::<f32>()?;
    let mut results = Vec::new();
    for ((&label, b), &score) in labels.iter().zip(boxes.as_chunks::<4>().0).zip(scores) {
        if score < threshold {
            continue;
        }
        let [x, y, r, d] = std::array::from_fn(|i| {
            (b[i] as u32).min(if i % 2 == 0 {
                img.width()
            } else {
                img.height()
            })
        });
        if r > x && d > y {
            results.push(Prediction {
                x,
                y,
                w: r - x,
                h: d - y,
                score,
                label,
            });
        }
    }
    Ok(results)
}

#[derive(Debug)]
struct Prediction {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    score: f32,
    label: i64,
}

// Preserve glyph resolution on lines longer than the model canvas.
// Overlap by two glyph widths and discard edge predictions at each seam.
fn recognize(
    model: &mut Session,
    img: &RgbImage,
    size: [u32; 2],
    vertical: bool,
) -> ort::Result<Vec<Prediction>> {
    let (w, h) = img.dimensions();
    let (length, unit) = if vertical { (h, w) } else { (w, h) };
    let pieces = length
        .div_ceil(unit * if vertical { 11 } else { 24 })
        .min(16);
    if pieces == 1 {
        return infer(model, img, size, 0.035);
    }
    let mut chars = vec![];
    for i in 0..pieces {
        let start = i * length / pieces;
        let end = (i + 1) * length / pieces;
        let left = start.saturating_sub(2 * unit);
        let span = (end + 2 * unit).min(length) - left;
        let part = if vertical {
            image::imageops::crop_imm(img, 0, left, w, span)
        } else {
            image::imageops::crop_imm(img, left, 0, span, h)
        };
        for mut p in infer(model, &part.to_image(), size, 0.035)? {
            let center = if vertical {
                p.y += left;
                p.y + p.h / 2
            } else {
                p.x += left;
                p.x + p.w / 2
            };
            if (start..end).contains(&center) {
                chars.push(p);
            }
        }
    }
    Ok(chars)
}

// A long line may start inside the first character. Extend only the edge
// with actual contrast outside it: empty margins hallucinate punctuation.
fn crop_bounds(img: &RgbImage, r: &Prediction) -> (u32, u32, u32, u32) {
    let Prediction { x, y, w, h, .. } = *r;
    if h * 4 > w * 5 {
        return (x, y, w, h);
    }
    let edge = |start: u32, end: u32| {
        let mut bright = 0;
        let mut dark = 0;
        for i in start..end {
            for j in y..y + h {
                let rgb = img.get_pixel(i, j).0;
                bright += u32::from(rgb.iter().all(|&v| v >= 220));
                dark += u32::from(rgb.iter().all(|&v| v <= 60));
            }
        }
        bright >= h && dark >= h
    };
    let margin = h * 2 / 3;
    let left = x.saturating_sub(margin);

    if w > 12 * h && edge(left, x.saturating_sub(h / 3)) {
        return (left, y, x + w - left, h);
    }
    // Add vertical breathing room to small type, square menu buttons and long lines.
    let pad = if w > 10 * h || w < 2 * h || h <= 32 {
        (h + 8) / 16
    } else {
        0
    };
    let top = y.saturating_sub(pad);
    (x, top, w, (y + h + pad).min(img.height()) - top)
}

impl Engine {
    // Reflow uncertain vertical columns into one horizontal strip. Reuse the
    // original glyph coordinates and accept only high-confidence kanji.
    fn recheck_column(
        &mut self,
        crop: &RgbImage,
        kept: &mut [(u32, u32, char, f32)],
    ) -> ort::Result<()> {
        let (w, h) = crop.dimensions();
        if w <= 256
            && kept.iter().any(|p| p.3 < 0.7 && matches!(p.2, '一'..='鿿'))
            && (2..=16).contains(&kept.len())
        {
            let mut strip = RgbImage::new(w * kept.len() as u32, w);
            for (i, (a, n, _, _)) in kept.iter().enumerate() {
                let start = (a + n / 2).saturating_sub(w / 2).min(h - w);
                image::imageops::replace(
                    &mut strip,
                    &image::imageops::crop_imm(crop, 0, start, w, w).to_image(),
                    i as i64 * w as i64,
                    0,
                );
            }
            for p in infer(&mut self.horizontal, &strip, [960, 32], 0.80)? {
                if let Some((_, _, c, score)) = kept.get_mut(((p.x + p.w / 2) / w) as usize) {
                    if *score < 0.7 && matches!(*c, '一'..='鿿') {
                        if let Some(k @ '一'..='鿿') = char::from_u32(p.label as u32) {
                            *c = k;
                            *score = p.score;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn read(&mut self, img: &RgbImage) -> ort::Result<Vec<Line>> {
        let mut lines = vec![];
        let mut budget = 4;
        let regions = infer(&mut self.detect, img, [960, 544], 0.33)?;
        let mut remaining = regions.len();
        for region in regions {
            remaining -= 1;
            let Prediction { w, h, .. } = region;
            let vertical = h * 4 > w * 5;
            let (x, y, w, h) = crop_bounds(img, &region);
            let (model, size) = if vertical {
                (&mut self.vertical, [32, 480])
            } else {
                (&mut self.horizontal, [960, 32])
            };
            let mut crop = image::imageops::crop_imm(img, x, y, w, h).to_image();
            // Restore contrast for dimmed dialogue during scene fades.
            let (min, max) = crop
                .as_raw()
                .iter()
                .fold((255u8, 0u8), |(lo, hi), &v| (lo.min(v), hi.max(v)));
            if (10..65).contains(&(max - min)) {
                for v in crop.as_mut() {
                    *v = (u16::from((*v).clamp(min, max) - min) * 255 / u16::from(max - min)) as u8;
                }
            }
            // Keep color for illustrated scenes. On monochrome dark text pages
            // normalize slanted strokes before recognition, after detection.
            if !vertical
                && w > 8 * h
                && crop
                    .pixels()
                    .step_by(7)
                    .filter(|p| p.0.iter().all(|c| *c < 60))
                    .count()
                    * 14
                    > (w * h) as usize
            {
                let mut mask = image::GrayImage::from_fn(w, h + 2, |i, j| {
                    image::Luma([if j == 0 || j > h || crop.get_pixel(i, j - 1)[1] < 128 {
                        255
                    } else {
                        0
                    }])
                });
                if super::straighten(&mut mask) {
                    crop = RgbImage::from_fn(w, h, |i, j| {
                        image::Rgb([255 - mask.get_pixel(i, j + 1)[0]; 3])
                    });
                }
            }
            // Keep runner-up labels below the detection threshold for contextual scoring.
            let mut chars = recognize(model, &crop, size, vertical)?;
            chars.sort_by(|a, b| b.score.total_cmp(&a.score));
            let mut kept = Vec::new();
            for p in chars.iter().take_while(|p| p.score >= 0.1) {
                let Some(c) = u32::try_from(p.label).ok().and_then(char::from_u32) else {
                    continue;
                };
                if c.is_control() || c.is_whitespace() {
                    continue;
                }
                let (a, n) = if vertical { (p.y, p.h) } else { (p.x, p.w) };
                // Competing predictions for one glyph overlap along the reading axis.
                if kept.iter().any(|&(b, m, _, _)| {
                    let overlap = (a + n).min(b + m).saturating_sub(a.max(b));
                    overlap * 10 > 3 * n.min(m)
                }) {
                    continue;
                }
                // Tiny outlined dots can be classified as zeros. Leave full-height numbers alone.
                let c = if !vertical && c == '0' && p.h * 2 < h && p.w * 2 < h {
                    '・'
                } else {
                    c
                };
                kept.push((a, n, c, p.score));
            }
            kept.sort_by_key(|&(a, _, _, _)| a);
            if vertical {
                self.recheck_column(&crop, &mut kept)?;
            }
            // Reserve a slot for each remaining region before spending spare
            // capacity on typography. Weak kanji always have priority.
            let weak_kanji = kept.len() >= 3
                && kept
                    .iter()
                    .any(|p| matches!(p.2, '一'..='鿿') && p.3 < if h <= 16 { 0.62 } else { 0.25 });
            if !vertical
                && budget > 0
                && w <= h * 27
                && (weak_kanji || (budget > remaining && fusion::needs_review(&kept, h)))
            {
                if let Some(reader) = &mut self.backup {
                    budget -= 1;
                    match reader.read(&crop) {
                        Ok(second) => {
                            if weak_kanji {
                                paddle::reconcile(&mut kept, &second);
                            }
                            fusion::verify(&mut kept, &second, w, h);
                        }
                        Err(e) => {
                            tracing::warn!(%e,"Secondary OCR unavailable");
                            self.backup = None;
                        }
                    }
                }
            }
            context::correct(&mut kept, &chars, vertical);
            if !vertical {
                fusion::typography(&mut kept, h);
            }
            // Ellipsis dots often score poorly on translucent choice menus.
            // Keep their positions but measure confidence on readable glyphs.
            let mut confidence = 0.;
            let mut words = 0;
            let mut centers = Vec::new();
            let mut text = String::new();
            let mut i = 0;
            while i < kept.len() {
                let (a, n, c, score) = kept[i];
                if matches!(c, '・' | '.' | '…') {
                    let count = kept[i..]
                        .iter()
                        .take_while(|p| matches!(p.2, '・' | '.' | '…'))
                        .count();
                    if count >= 3 {
                        let last = kept[i + count - 1];
                        let width = last.0 + last.1 - a;
                        let unit = if vertical { w } else { h };
                        let dots = if width >= unit * 3 / 2 { 2 } else { 1 };
                        for j in 0..dots {
                            text.push('…');
                            centers.push(a + width * (2 * j + 1) / (2 * dots));
                        }
                        i += count;
                        continue;
                    }
                }
                i += 1;
                if crate::texthook::cleaner::is_reading_char(c) {
                    confidence += score * 100.;
                    words += 1;
                } else if score < 0.2 && (i == 1 || i == kept.len()) {
                    continue;
                }
                centers.push(a + n / 2);
                text.push(c);
            }
            // Meiki occasionally transposes adjacent glyph labels in these compounds.
            for (wrong, right) in [
                ("談冗", "冗談"),
                ("儡傀", "傀儡"),
                ("汰淘", "淘汰"),
                ("攣痙", "痙攣"),
                ("酊酩", "酩酊"),
                ("哭慟", "慟哭"),
            ] {
                if text.contains(wrong) {
                    text = text.replace(wrong, right);
                }
            }
            let line = Line {
                x,
                y,
                w,
                h,
                vertical,
                centers,
                text,
                confidence,
                words,
            };
            if line.valid() && (region.score >= 0.5 || confidence >= 85. * words as f32) {
                lines.push(line)
            }
        }
        // Exclude small kana annotations immediately above their kanji.
        let is_ruby = |l: &Line| {
            !l.vertical
                && l.text
                    .chars()
                    .all(|c| matches!(c, 'ぁ'..='ゖ'|'ァ'..='ヺ'|'ー'))
                && lines.iter().any(|base| {
                    !base.vertical
                        && l.h * 5 <= base.h * 3
                        && l.y + l.h <= base.y + base.h / 5
                        && base.y <= l.y + l.h + base.h / 3
                        && l.x + l.w / 2 >= base.x
                        && l.x + l.w / 2 < base.x + base.w
                        && base.text.chars().any(|c| matches!(c, '一'..='鿿'))
                })
        };
        let ruby: Vec<_> = lines.iter().map(is_ruby).collect();
        lines = lines
            .into_iter()
            .zip(ruby)
            .filter_map(|(l, annotation)| (!annotation).then_some(l))
            .collect();
        lines.sort_by_key(|l| {
            if l.vertical {
                (1, u32::MAX - l.x, l.y)
            } else {
                (0, l.center(), l.x)
            }
        });
        fusion::join_fragments(&mut lines);
        Ok(lines)
    }
}

pub(in crate::commands::ocr) async fn analyze(
    img: DynamicImage,
    window: String,
    session: i64,
) -> Result<Frame, String> {
    static ENGINE: OnceLock<Result<Mutex<Engine>, String>> = OnceLock::new();
    tokio::task::spawn_blocking(move || {
        let engine = ENGINE
            .get_or_init(|| Engine::new().map(Mutex::new).map_err(|e| e.to_string()))
            .as_ref()
            .map_err(Clone::clone)?;
        let rgb = img.into_rgb8();
        let lines = engine
            .lock()
            .map_err(|_| "nagato-ocr unavailable")?
            .read(&rgb)
            .map_err(|e| e.to_string())?;
        Ok(Frame {
            session,
            window,
            width: rgb.width(),
            height: rgb.height(),
            lines,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tokio::test]
async fn screenshots() {
    for name in [
        "KOTO_MA",
        "KOTO_CHOICES",
        "KOTO_PAGE",
        "KOTO_SCENE",
        "KOTO_OCR_FIXTURE",
    ] {
        let Ok(path) = std::env::var(name) else {
            continue;
        };
        let img = image::open(path).unwrap();
        let now = std::time::Instant::now();
        let f = analyze(img, "game".into(), 1).await.unwrap();
        let text = f.dialogue(0, 100);
        println!("{} {:?} {}", name, now.elapsed(), text);
        match name {
            "KOTO_MA" => assert!(text.contains("まったくもう") && text.contains("冗談")),
            "KOTO_CHOICES" => {
                assert_eq!(text, "ううん……誰……？\n……リリス……？");
                for (x, y, c) in [
                    (800., 558., 'う'),
                    (844., 558., 'う'),
                    (880., 558., 'ん'),
                    (1000., 558., '誰'),
                    (900., 656., 'リ'),
                    (943., 656., 'リ'),
                    (980., 656., 'ス'),
                ] {
                    let (line, at) = f.hit([x / 1920., y / 1200.]).unwrap();
                    assert_eq!(line.chars().nth(at), Some(c));
                }
            }
            "KOTO_PAGE" => {
                for token in [
                    "第二章",
                    "ドキドキ大冒険",
                    "二次元の美少女",
                    "超越性",
                    "魔王",
                    "昇華",
                    "NPC",
                ] {
                    assert!(text.contains(token), "{token}")
                }
            }
            "KOTO_SCENE" => {
                assert!(text.contains("リリスよ。もう忘れたの"));
                let (s, i) = f.hit([1025. / 1920., 960. / 1200.]).unwrap();
                assert_eq!(s.chars().nth(i), Some('忘'));
            }
            _ => assert!(text.contains("早く起きて、遅刻するわよ。")),
        }
    }
}

#[tokio::test]
async fn bundled_models_accept_blank_screen() {
    let img = DynamicImage::new_rgb8(320, 180);
    let f = analyze(img, "game".into(), 1).await.unwrap();
    assert!(f.lines.is_empty());
}

#[tokio::test]
async fn recognizes_both_axes_and_maps_the_pointer() {
    let img =
        image::load_from_memory(include_bytes!("../../../../tests/fixtures/reading.png")).unwrap();
    let frame = analyze(img, "game".into(), 1).await.unwrap();

    assert_eq!(frame.dialogue(60, 80), "日本語を勉強しています。");
    assert!(frame.dialogue(0, 60).contains("春夏秋冬"));
    for (x, y, expected) in [(297., 372., '勉'), (825., 159., '夏')] {
        let (text, i) = frame.hit([x / 960., y / 544.]).unwrap();
        assert_eq!(text.chars().nth(i), Some(expected));
    }
}

#[tokio::test]
#[ignore = "Run scripts/ocr-bench.py to generate local cases"]
async fn benchmark_pages() {
    let Some(root) = std::env::var_os("KOTO_BENCH").map(std::path::PathBuf::from) else {
        return;
    };
    analyze(DynamicImage::new_rgb8(960, 544), String::new(), 1)
        .await
        .unwrap();
    let mut pages = Vec::new();
    for path in std::fs::read_to_string(root.join("cases")).unwrap().lines() {
        let img = image::open(root.join(path)).unwrap();
        let start = std::time::Instant::now();
        let frame = if let Some(dir) = std::env::var_os("KOTO_TESSDATA") {
            super::analyze(
                std::path::Path::new(&dir),
                &super::mask(img),
                String::new(),
                1,
            )
            .await
            .unwrap()
        } else {
            analyze(img, String::new(), 1).await.unwrap()
        };
        pages.push(serde_json::json!({"ms":start.elapsed().as_millis(),"lines":frame.dialogue(0,100).lines().collect::<Vec<_>>()}));
    }
    std::fs::write(
        root.join("results.json"),
        serde_json::to_vec(&pages).unwrap(),
    )
    .unwrap();
}

#[tokio::test]
async fn single_character_menu_entries_are_readable_and_targetable() {
    let img =
        image::load_from_memory(include_bytes!("../../../../tests/fixtures/menu.png")).unwrap();
    let frame = analyze(img, "game".into(), 1).await.unwrap();
    assert_eq!(frame.dialogue(0, 100), "終了\n戻る\n誰\n夢\n声\n旅");
    for (index, expected) in ["誰", "夢", "声", "旅"].into_iter().enumerate() {
        let point = [0.5, (290. + 95. * index as f64) / 720.];
        assert_eq!(frame.hit(point), Some((expected.to_owned(), 0)));
    }
}

#[test]
fn avoids_blank_margins_but_recovers_clipped_strokes() {
    let mut img = RgbImage::new(480, 48);
    let r = Prediction {
        x: 30,
        y: 5,
        w: 420,
        h: 30,
        score: 0.9,
        label: 0,
    };
    assert_eq!(crop_bounds(&img, &r).0, 30);
    for y in 6..34 {
        for x in 13..17 {
            img.put_pixel(x, y, image::Rgb([255; 3]));
        }
    }
    assert_eq!(crop_bounds(&img, &r).0, 10);
    let at_edge = Prediction { x: 0, y: 0, ..r };
    assert_eq!(crop_bounds(&img, &at_edge), (0, 0, 420, 32));
}

/// Replay a weak glyph and a competing recognition without running inference.
#[cfg(feature = "benchmarks")]
pub(crate) fn replay(
    text: &str,
    index: usize,
    alternative: char,
    score: f32,
    vertical: bool,
) -> String {
    let mut glyphs: Vec<_> = text
        .chars()
        .enumerate()
        .map(|(i, c)| (20 * i as u32, 20, c, if i == index { score } else { 0.99 }))
        .collect();
    let at = index as u32 * 20;
    let prediction = Prediction {
        x: if vertical { 0 } else { at },
        y: if vertical { at } else { 0 },
        w: 20,
        h: 20,
        label: alternative as i64,
        score: 0.34,
    };
    context::correct(&mut glyphs, &[prediction], vertical);
    glyphs.into_iter().map(|g| g.2).collect()
}
