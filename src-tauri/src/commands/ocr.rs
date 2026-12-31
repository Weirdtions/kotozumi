//! Local manual and opt-in automatic dialogue recognition.
mod screen;
use crate::{
    audio,
    state::AppState,
    texthook::{cleaner::normalize_text, count_reading_chars, CleanedLine},
};
use image::{DynamicImage, ImageFormat};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{io::Cursor, path::Path, process::Stdio, time::Duration};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::watch;
use tokio::{io::AsyncWriteExt, process::Command, time::timeout};

const MODEL_HASH: &str = "1f5de9236d2e85f5fdf4b3c500f2d4926f8d9449f28f5394472d9e8d83b91b4d";

async fn model(dir: &Path) -> Result<(), String> {
    let file = dir.join("jpn.traineddata");
    if file.is_file() {
        return Ok(());
    }
    let bytes = reqwest::Client::new()
        .get("https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/main/jpn.traineddata")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|_| "model")?
        .error_for_status()
        .map_err(|_| "model")?
        .bytes()
        .await
        .map_err(|_| "model")?;
    if format!("{:x}", Sha256::digest(&bytes)) != MODEL_HASH {
        return Err("model".into());
    }
    std::fs::create_dir_all(dir).map_err(|_| "model")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "model")?;
    std::io::Write::write_all(&mut tmp, &bytes).map_err(|_| "model")?;
    tmp.persist(file).map_err(|_| "model")?;
    Ok(())
}

fn crop(img: DynamicImage, top: u32, bottom: u32) -> Result<Vec<u8>, String> {
    if top >= bottom || bottom > 100 || img.height() < 100 || img.width() < 10 {
        return Err("area".into());
    }
    let y = img.height() * top / 100;
    let band = img
        .crop_imm(
            img.width() / 10,
            y,
            img.width() * 8 / 10,
            img.height() * bottom / 100 - y,
        )
        .to_luma8();
    encode(threshold(band))
}

fn threshold(mut band: image::GrayImage) -> image::GrayImage {
    for v in band.as_mut() {
        *v = if *v > 102 { 0 } else { 255 };
    }
    band
}

fn encode(band: image::GrayImage) -> Result<Vec<u8>, String> {
    let mut png = Cursor::new(Vec::new());
    band.write_to(&mut png, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(png.into_inner())
}

async fn recognize(dir: &Path, png: Vec<u8>) -> Result<String, String> {
    let raw = tesseract(dir, png, &["--psm", "6"]).await?;
    let text = raw.split_whitespace().collect::<String>();
    if count_reading_chars(&text) == 0 {
        return Err("empty".into());
    }
    Ok(text)
}
async fn tesseract(dir: &Path, png: Vec<u8>, args: &[&str]) -> Result<String, String> {
    let mut child = Command::new("tesseract")
        .args(["stdin", "stdout", "--tessdata-dir"])
        .arg(dir)
        .args(["-l", "jpn"])
        .args(args)
        .env("OMP_THREAD_LIMIT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "binary")?;
    let mut stdin = child.stdin.take().ok_or("binary")?;
    let (written, result) = tokio::join!(
        async move {
            let r = stdin.write_all(&png).await;
            drop(stdin);
            r
        },
        child.wait_with_output()
    );
    let out = result.map_err(|_| "binary")?;
    if !out.status.success() || written.is_err() {
        return Err("model".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[tauri::command]
pub async fn read_dialogue(
    state: State<'_, AppState>,
    session_id: i64,
    top: u32,
    bottom: u32,
) -> Result<String, String> {
    let active = state.telemetry.snapshot();
    if active.session_id != Some(session_id) {
        return Err("session".into());
    }
    let mut target = audio::target(
        &state,
        active.vn_id,
        &super::mining::mining_settings(state.clone()),
    )
    .await;
    target.fallback = false;
    let dir = state.paths.data_dir.join("runtime/ocr");
    tokio::time::sleep(Duration::from_secs(3)).await;
    if state.telemetry.snapshot().session_id != Some(session_id) {
        return Err("session".into());
    }
    let img = timeout(Duration::from_secs(5), state.platform.screenshot(&target))
        .await
        .map_err(|_| "timeout")??;
    if top >= bottom || bottom > 100 || img.height() < 100 || img.width() < 10 {
        return Err("area".into());
    }
    match screen::nagato_ocr::analyze(img.clone(), String::new(), session_id).await {
        Ok(frame) => {
            let text = frame.dialogue(top, bottom);
            if !text.is_empty() {
                return Ok(text);
            }
        }
        Err(error) => {
            tracing::warn!(%error, engine = %screen::nagato_ocr::engine_id(), "Manual OCR failed")
        }
    }
    let png = tokio::task::spawn_blocking(move || crop(img, top, bottom))
        .await
        .map_err(|e| e.to_string())??;
    model(&dir).await?;
    timeout(Duration::from_secs(10), recognize(&dir, png))
        .await
        .map_err(|_| "timeout")?
}

#[tauri::command]
pub async fn accept_dialogue(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: i64,
    text: String,
) -> Result<(), String> {
    let content = normalize_text(&text);
    let char_count = count_reading_chars(&content);
    if char_count == 0 || content.len() > 8192 {
        return Err("empty".into());
    }
    if state.telemetry.snapshot().session_id != Some(session_id) {
        return Err("session".into());
    }
    state
        .telemetry
        .ingest_line(
            &state.repo,
            &app,
            CleanedLine {
                content,
                char_count,
            },
            chrono::Utc::now(),
            Some(session_id),
        )
        .await
}

#[test]
fn isolates_dialogue_band() {
    let mut img = image::GrayImage::new(100, 200);
    img.put_pixel(10, 150, image::Luma([255]));
    let img = DynamicImage::ImageLuma8(img);
    assert!(crop(img.clone(), 90, 75).is_err());
    let band = image::load_from_memory(&crop(img, 75, 90).unwrap())
        .unwrap()
        .to_luma8();
    assert_eq!(band.dimensions(), (80, 30));
    assert_eq!(&band.as_raw()[..2], &[0, 255]);
}

#[tokio::test]
async fn local_ocr_fixture() {
    let Ok(path) = std::env::var("KOTO_OCR_FIXTURE") else {
        return;
    };
    let dir = std::env::var("KOTO_OCR_DATA").unwrap();
    let png = crop(image::open(path).unwrap(), 75, 90).unwrap();
    let (text, fallback) = with_backup(
        Err("forced failure".into()),
        recognize(Path::new(&dir), png),
    )
    .await
    .unwrap();
    assert!(fallback);
    assert_eq!(text, std::env::var("KOTO_OCR_EXPECTED").unwrap());
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Options {
    enabled: bool,
    top: u32,
    bottom: u32,
    #[serde(default)]
    key: crate::platform::overlay::Key,
}
#[derive(Clone, Copy, PartialEq)]
struct Job {
    session: i64,
    vn: i64,
    options: Options,
}

pub struct Controller(watch::Sender<Option<Job>>, screen::Cache);
impl Default for Controller {
    fn default() -> Self {
        Self(watch::channel(None).0, Default::default())
    }
}
impl Controller {
    pub fn active(&self, session: Option<i64>) -> bool {
        self.0.borrow().is_some_and(|j| Some(j.session) == session)
    }
    pub fn stop(&self) {
        self.0.send_replace(None);
        self.1.clear();
    }
}

#[tauri::command]
pub async fn configure_auto_ocr(
    state: State<'_, AppState>,
    session_id: i64,
    options: Option<Options>,
) -> Result<Options, String> {
    let active = state.telemetry.snapshot();
    let vn = active.vn_id.ok_or("session")?;
    if active.session_id != Some(session_id) {
        return Err("session".into());
    }
    let game = state.repo.require_vn(vn).await.map_err(|e| e.to_string())?;
    let key = format!(
        "ocr.band.{}",
        game.vn_uuid.unwrap_or_else(|| vn.to_string())
    );
    let cfg = if let Some(cfg) = options {
        if cfg.bottom > 100 || cfg.top >= cfg.bottom {
            return Err("area".into());
        }
        state
            .repo
            .set_setting(&key, Some(&format!("{},{}", cfg.top, cfg.bottom)))
            .await
            .map_err(|e| e.to_string())?;
        state
            .repo
            .set_setting(
                "ocr.modifier",
                Some(&serde_json::to_string(&cfg.key).map_err(|e| e.to_string())?),
            )
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("UPDATE vns SET auto_hook=? WHERE id=? AND deleted_at IS NULL")
            .bind(cfg.enabled)
            .bind(vn)
            .execute(state.repo.pool())
            .await
            .map_err(|e| e.to_string())?;
        cfg
    } else {
        let (top, bottom) = state
            .repo
            .get_setting(&key)
            .await
            .map_err(|e| e.to_string())?
            .and_then(|v| {
                let (a, b) = v.split_once(',')?;
                Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))
            })
            .filter(|(a, b)| a < b && *b <= 100)
            .unwrap_or((0, 100));
        Options {
            key: state
                .repo
                .get_setting("ocr.modifier")
                .await
                .map_err(|e| e.to_string())?
                .and_then(|k| serde_json::from_str(&k).ok())
                .unwrap_or_default(),
            enabled: game.auto_hook,
            top,
            bottom,
        }
    };
    if state.telemetry.snapshot().session_id != Some(session_id) {
        return Err("session".into());
    }
    if cfg.enabled {
        state.texthook.disconnect();
    }
    let next = cfg.enabled.then_some(Job {
        vn,
        session: session_id,
        options: cfg,
    });
    state.ocr.0.send_if_modified(|current| {
        if *current == next {
            return false;
        }
        *current = next;
        true
    });
    Ok(cfg)
}

// Compare frame luminance before running OCR. Ignore small changes
// such as a blinking cursor, but compare against the original stable frame
// so incremental typewriter animation cannot drift indefinitely.
#[derive(Default)]
struct Changes {
    mask: Option<image::GrayImage>,
    fallback: bool,
    processed: bool,
    moving_frames: u8,
    preview: Option<String>,
    provisional: Option<String>,
    last: String,
}
impl Changes {
    fn stable(&mut self, band: image::GrayImage) -> bool {
        let changed = self.mask.as_ref().is_none_or(|old| {
            old.dimensions() != band.dimensions()
                || old
                    .as_raw()
                    .iter()
                    .zip(band.as_raw())
                    .filter(|(a, b)| a.abs_diff(**b) >= 12)
                    .take(32)
                    .count()
                    >= 32
        });
        if changed {
            self.preview = None;
            self.mask = Some(band);
            self.processed = false;
            self.moving_frames = self.moving_frames.saturating_add(1);
            // For animated backgrounds, compare two OCR results instead of waiting forever.
            return self.moving_frames >= 3;
        }
        self.moving_frames = 0;
        !self.processed
    }
    fn confirm(&mut self, text: String) -> Option<String> {
        self.processed = true;
        if self.moving_frames >= 3 {
            self.moving_frames = 1;
            if self.provisional.as_ref() != Some(&text) {
                self.provisional = Some(text);
                self.processed = false;
                return None;
            }
        }
        self.provisional = None;
        self.candidate(&text).then_some(text)
    }
    fn candidate(&self, text: &str) -> bool {
        if !text
            .chars()
            .any(|c| matches!(c,'ぁ'..='ゖ'|'ァ'..='ヺ'|'一'..='鿿'|'々'))
        {
            return false;
        }
        let key = |s: &str| {
            s.chars()
                .filter(|&c| crate::texthook::cleaner::is_reading_char(c))
                .collect::<String>()
        };
        key(text) != key(&self.last)
    }
}

// A blank frame is a valid result. Running a second OCR pass on artwork
// would turn false positives into history entries.
async fn with_backup<T>(
    primary: Result<T, String>,
    backup: impl std::future::Future<Output = Result<T, String>>,
) -> Result<(T, bool), String> {
    match primary {
        Ok(value) => Ok((value, false)),
        Err(error) => {
            tracing::warn!(%error, engine = %screen::nagato_ocr::engine_id(), "Using Tesseract fallback");
            backup.await.map(|value| (value, true))
        }
    }
}
#[tokio::test]
async fn fallback_only_on_failure() {
    assert_eq!(
        with_backup(Ok(""), async { panic!("unexpected fallback") })
            .await
            .unwrap(),
        ("", false)
    );
    assert_eq!(
        with_backup(Err("inference".into()), async { Ok("日本語") })
            .await
            .unwrap(),
        ("日本語", true)
    );
}

async fn scan(st: &AppState, job: Job, changes: &mut Changes) -> Result<Option<String>, String> {
    let settings = st
        .mining
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let mut target = audio::target(st, Some(job.vn), &settings).await;
    target.fallback = false;
    if st.ocr.1.showing() {
        return Ok(None);
    }
    let window = st.platform.ocr_window(&target).await?;
    target.pinned = Some(window.clone());
    target.ocr_band = Some((0, 100));
    let img = timeout(Duration::from_secs(4), st.platform.screenshot(&target))
        .await
        .map_err(|_| "timeout")??;
    let (mask, img) = tokio::task::spawn_blocking(move || (img.to_luma8(), img))
        .await
        .map_err(|e| e.to_string())?;
    // Publish geometry on the first new frame. Only commit stable text to history.
    let stable = changes.stable(mask);
    if !stable && changes.moving_frames != 1 {
        return Ok(None);
    }
    if stable && changes.moving_frames == 0 {
        if let Some(text) = changes.preview.take() {
            return Ok(changes.confirm(text));
        }
    }
    let primary = screen::nagato_ocr::analyze(img.clone(), window.clone(), job.session).await;
    let dir = st.paths.data_dir.join("runtime/ocr");
    let (frame, fallback) = with_backup(primary, async {
        let band = tokio::task::spawn_blocking(move || screen::mask(img))
            .await
            .map_err(|e| e.to_string())?;
        model(&dir).await?;
        screen::analyze(&dir, &band, window, job.session).await
    })
    .await?;
    changes.fallback = fallback;
    let text = frame.dialogue(job.options.top, job.options.bottom);
    if *st.ocr.0.borrow() == Some(job) {
        st.ocr.1.update(frame);
    }
    if !stable {
        changes.preview = Some(text);
        return Ok(None);
    }
    Ok(changes.confirm(text))
}

pub async fn supervise(app: AppHandle) {
    let st = app.state::<AppState>();
    tauri::async_runtime::spawn(screen::hover(app.clone()));
    let mut rx = st.ocr.0.subscribe();
    loop {
        st.ocr.1.clear();
        let current = *rx.borrow_and_update();
        let Some(job) = current else {
            if rx.changed().await.is_err() {
                return;
            }
            continue;
        };
        let mut changes = Changes::default();
        if let Ok(lines) = st.repo.list_recent_lines(Some(job.vn), 1).await {
            if let Some(line) = lines.first().filter(|l| l.session_id == job.session) {
                changes.last = line.content.clone()
            }
        }
        let mut status = String::new();
        let mut delay = Duration::ZERO;
        loop {
            if st.telemetry.snapshot().session_id != Some(job.session) {
                st.ocr.0.send_if_modified(|cur| {
                    if *cur == current {
                        *cur = None;
                        true
                    } else {
                        false
                    }
                });
                break;
            }
            let frame = tokio::select! {
                _=rx.changed()=>break,
                result=async{tokio::time::sleep(delay).await;scan(&st,job,&mut changes).await}=>result,
            };
            if *rx.borrow() != current || st.telemetry.snapshot().session_id != Some(job.session) {
                break;
            }
            let next = match frame {
                Ok(Some(content)) => {
                    let line = CleanedLine {
                        char_count: count_reading_chars(&content),
                        content: content.clone(),
                    };
                    match st
                        .telemetry
                        .ingest_line(&st.repo, &app, line, chrono::Utc::now(), Some(job.session))
                        .await
                    {
                        Ok(()) => {
                            changes.last = content;
                            String::from("reading")
                        }
                        Err(e) => {
                            changes.processed = false;
                            e
                        }
                    }
                }
                Ok(None) => String::from("reading"),
                Err(e) => {
                    st.ocr.1.clear();
                    changes.mask = None;
                    changes.moving_frames = 0;
                    changes.provisional = None;
                    e
                }
            };
            let next = if changes.fallback && next == "reading" {
                String::from("fallback")
            } else {
                next
            };
            delay = Duration::from_millis(match next.as_str() {
                "reading" | "fallback" => 200,
                "focus" => 650,
                _ => 2500,
            });
            if next != status {
                status = next;
                let _ = app.emit_to("reader", "ocr-status", (job.session, &status));
            }
        }
    }
}

#[test]
fn waits_for_stable_text_and_skips_unchanged_frames() {
    let mut changes = Changes::default();
    let mask = |n: usize| {
        let mut band = image::GrayImage::new(100, 20);
        band.as_mut()[..n].fill(255);
        band
    };
    assert!(!changes.stable(mask(50)));
    assert!(!changes.stable(mask(200)));
    assert!(changes.stable(mask(200)));
    changes.processed = true;
    assert!(!changes.stable(mask(210)));
    assert!(!changes.stable(mask(300)));
    assert!(changes.stable(mask(300)));
}
#[test]
fn ignores_non_dialogue_and_punctuation_flicker() {
    let mut changes = Changes {
        last: "「起きて！」".into(),
        ..Default::default()
    };
    assert!(!changes.candidate("起きて。"));
    assert!(!changes.candidate("History Options 123"));
    assert!(changes.candidate("遅刻するよ"));
    changes.last = "遅刻するよ".into();
    assert!(changes.candidate("起きて！"));
}

#[test]
fn animated_background_requires_matching_recognitions() {
    let mut changes = Changes::default();
    let frame = |v| image::GrayImage::from_pixel(40, 30, image::Luma([v]));
    assert!(!changes.stable(frame(0)));
    assert!(!changes.stable(frame(255)));
    assert!(changes.stable(frame(0)));
    assert_eq!(changes.confirm("おは".into()), None);
    assert!(!changes.stable(frame(255)));
    assert!(changes.stable(frame(0)));
    assert_eq!(changes.confirm("おはよう".into()), None);
    assert!(!changes.stable(frame(255)));
    assert!(changes.stable(frame(0)));
    assert_eq!(
        changes.confirm("おはよう".into()).as_deref(),
        Some("おはよう")
    );
}

#[test]
fn closing_reader_disables_only_its_ocr_source() {
    let controller = Controller::default();
    controller.0.send_replace(Some(Job {
        session: 1,
        vn: 2,
        options: Options {
            enabled: true,
            key: Default::default(),
            top: 75,
            bottom: 90,
        },
    }));
    assert!(controller.active(Some(1)));
    assert!(!controller.active(Some(2)));
    controller.stop();
    assert!(!controller.active(Some(1)));
}

/// Run the production CPU recognizer and full-window history filter without a desktop.
#[cfg(feature = "benchmarks")]
pub async fn benchmark_dialogue(image: DynamicImage) -> Result<String, String> {
    Ok(screen::nagato_ocr::analyze(image, String::new(), 1)
        .await?
        .dialogue(0, 100))
}

#[cfg(feature = "benchmarks")]
pub(crate) use screen::nagato_ocr::replay;
