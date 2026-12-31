use crate::{
    db::models::Vn,
    error::{AppError, AppResult},
    games::{self, steam::Game},
    state::AppState,
};
use tauri::State;

#[tauri::command]
pub async fn scan_steam(state: State<'_, AppState>) -> AppResult<Vec<Game>> {
    games::discover(state.platform.clone(), None).await
}
#[tauri::command]
pub async fn detect_pe(path: String) -> String {
    games::pe::detect(path).into()
}
pub async fn steam_for(s: &AppState, vn: &Vn) -> AppResult<Option<Game>> {
    let Some(id) = vn.steam_app_id else {
        return Ok(None);
    };
    games::discover(s.platform.clone(), Some(id as u32))
        .await?
        .pop()
        .map(Some)
        .ok_or_else(|| AppError::NotFound("steamMissing".into()))
}
