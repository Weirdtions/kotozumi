//! Reading telemetry statistics, streaks and per-VN progress queries.

use tauri::State;

use crate::db::models::StatsOverview;
use crate::error::AppResult;
use crate::state::AppState;

#[tauri::command]
pub async fn get_stats_overview(state: State<'_, AppState>) -> AppResult<StatsOverview> {
    state.repo.get_stats_overview().await
}
