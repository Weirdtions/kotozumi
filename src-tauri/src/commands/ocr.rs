//! Explicit, single-frame OCR. Only reviewed text enters the reading session.
use crate::{
    audio,
    state::AppState,
    texthook::{cleaner::normalize_text, count_reading_chars, CleanedLine},
};
use image::{DynamicImage, ImageFormat};
use sha2::{Digest, Sha256};
use std::{io::Cursor, path::Path, process::Stdio, time::Duration};
use tauri::{AppHandle, State};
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
    let mut band = img
        .crop_imm(
            img.width() / 10,
            y,
            img.width() * 8 / 10,
            img.height() * bottom / 100 - y,
        )
        .to_luma8();
    for v in band.as_mut() {
        *v = if *v > 102 { 0 } else { 255 };
    }
    let mut png = Cursor::new(Vec::new());
    band.write_to(&mut png, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(png.into_inner())
}

async fn recognize(dir: &Path, png: Vec<u8>) -> Result<String, String> {
    let mut child = Command::new("tesseract")
        .args(["stdin", "stdout", "--tessdata-dir"])
        .arg(dir)
        .args(["-l", "jpn", "--psm", "6"])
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
    let text = String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .collect::<String>();
    if count_reading_chars(&text) == 0 {
        return Err("empty".into());
    }
    Ok(text)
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
    let text = recognize(Path::new(&dir), png).await.unwrap();
    assert_eq!(text, std::env::var("KOTO_OCR_EXPECTED").unwrap());
}
