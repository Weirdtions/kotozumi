use crate::{
    audio::{self, encoder},
    dictionary::invalid,
    error::AppResult,
    integrations::anki::Anki,
    mining::{self, Media, MineResult, Request, Settings},
    platform::capture::{jpeg, Window},
    state::AppState,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{sync::PoisonError, time::Duration};
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn mining_settings(state: State<'_, AppState>) -> Settings {
    state
        .mining
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}
#[tauri::command]
pub async fn save_mining_settings(state: State<'_, AppState>, settings: Settings) -> AppResult<()> {
    state.repo.save_mining(&settings).await?;
    *state.mining.lock().unwrap_or_else(PoisonError::into_inner) = settings;
    state.recorder.configure(None, None);
    Ok(())
}
#[tauri::command]
pub async fn list_capturable_windows(state: State<'_, AppState>) -> AppResult<Vec<Window>> {
    state.platform.windows().await.map_err(invalid)
}
#[tauri::command]
pub fn set_capture_window(state: State<'_, AppState>, id: Option<String>) {
    state
        .recorder
        .configure(None, Some((state.telemetry.snapshot().vn_id, id)));
}
#[tauri::command]
pub fn recording_status(state: State<'_, AppState>, enabled: Option<bool>) -> audio::Status {
    if enabled.is_some() {
        state.recorder.configure(enabled, None)
    }
    state.recorder.status(
        &mining_settings(state.clone()),
        state.telemetry.snapshot().vn_id,
    )
}
#[tauri::command]
pub async fn has_opus() -> bool {
    encoder::opus_available().await
}

async fn picture(
    st: &AppState,
    vn: Option<i64>,
    s: &Settings,
    width: u32,
) -> Result<Vec<u8>, String> {
    tokio::time::timeout(Duration::from_secs(4), async {
        let target = audio::target(st, vn, s).await;
        let img = st.platform.screenshot(&target).await?;
        let quality = s.image_quality;
        tokio::task::spawn_blocking(move || jpeg(img, width, quality))
            .await
            .map_err(|e| e.to_string())?
    })
    .await
    .map_err(|_| "La captura no respondió a tiempo".to_string())?
}
#[tauri::command]
pub async fn preview_mine_media(
    state: State<'_, AppState>,
    line_id: Option<i64>,
    settings: Settings,
) -> AppResult<Value> {
    settings.validate()?;
    let active = state.telemetry.snapshot();
    let (vn, ms) = if let Some(id) = line_id {
        let (l, next) = state.repo.mining_line(id).await?;
        let clip = state
            .recorder
            .clip(Some(l.session_id), l.captured_at, next, &settings);
        (Some(l.vn_id), clip.len() / settings.channels as usize / 48)
    } else {
        (
            active.vn_id,
            state.recorder.status(&settings, active.vn_id).buffered_ms,
        )
    };
    let (image, (duration, source)) = tokio::join!(
        picture(&state, vn, &settings, settings.image_max_width.min(480)),
        async {
            if line_id.is_none() && ms == 0 && settings.audio {
                audio::probe(&state, vn, &settings).await
            } else {
                (ms, String::new())
            }
        }
    );
    Ok(json!({
        "thumbnail":image.as_ref().ok().map(|b|STANDARD.encode(b)),
        "warning":image.err(),"durationMs":duration,"probeSource":source,
        "status":state.recorder.status(&settings,active.vn_id)
    }))
}
#[tauri::command]
pub async fn mine_to_anki(
    app: AppHandle,
    state: State<'_, AppState>,
    mut request: Request,
) -> AppResult<MineResult> {
    let _guard = state
        .mine_lock
        .try_lock()
        .map_err(|_| invalid("Ya hay una tarjeta en curso"))?;
    let mut s = mining_settings(state.clone());
    if request.text_only {
        s.image = false;
        s.audio = false;
    }
    let prefs = super::dictionary::dictionary_preferences(state.clone()).await?;
    let anki = Anki::new(&prefs.url)?;
    let (vn, session, next) = if request.line_id > 0 {
        let (l, next) = state.repo.mining_line(request.line_id).await?;
        request.text = l.content;
        request.captured_at = l.captured_at;
        (Some(l.vn_id), Some(l.session_id), next)
    } else {
        (None, None, None)
    };
    let title = if let Some(id) = vn {
        state.repo.require_vn(id).await?.title
    } else {
        "lector".into()
    };
    let mut media = Media::default();
    let clicked = chrono::Utc::now();
    let (image, audio) = tokio::join!(
        async {
            if s.image && !s.fields.picture.is_empty() {
                Some(picture(&state, vn, &s, s.image_max_width).await)
            } else {
                None
            }
        },
        async {
            if !s.audio || s.fields.audio.is_empty() {
                return None;
            }
            let mut end = next;
            if next.is_none()
                && s.post_pad_ms > 0
                && state.recorder.status(&s, vn).active
                && (clicked - request.captured_at).num_milliseconds() < s.max_duration_ms as i64
            {
                tokio::time::sleep(Duration::from_millis(s.post_pad_ms.into())).await;
                // A new line may have arrived while we collected the trailing audio.
                if request.line_id > 0 {
                    end = state
                        .repo
                        .mining_line(request.line_id)
                        .await
                        .ok()
                        .and_then(|(_, n)| n);
                }
                let stop = clicked + chrono::Duration::milliseconds(s.post_pad_ms.into());
                end = Some(end.unwrap_or(stop).min(stop));
            }
            let clip = state.recorder.clip(session, request.captured_at, end, &s);
            if !clip.is_empty() && clip.iter().any(|&v| v != 0) {
                Some(encoder::encode(clip, s.channels).await)
            } else {
                None
            }
        }
    );
    match image {
        Some(Ok(data)) => media.image = Some(data),
        Some(Err(e)) => media.warnings.push(e),
        None => {}
    }
    if audio.is_none() && s.audio && !s.fields.audio.is_empty() {
        media
            .warnings
            .push("Sin audio disponible para esta línea".into())
    }
    media.audio = audio;
    let result = mining::submit(
        &anki,
        state.repo.pool(),
        &s,
        &request,
        vn.unwrap_or(0),
        &title,
        media,
    )
    .await?;
    let _=app.emit("word-mined",json!({"expression":request.entry.expression,"reading":request.entry.reading,"state":result.known_state}));
    let _ = app.emit("known-words-changed", ());
    Ok(result)
}
