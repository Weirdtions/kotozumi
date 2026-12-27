//! WebSocket texthooker client (LunaTranslator / Textractor) with controlled exponential
//! backoff (`1s → 2s → 5s → 10s`), live URL switching and text deduplication.

pub mod cleaner;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;

use crate::error::{AppError, AppResult};
use crate::events::{TexthookStatus, TexthookStatusEvent};

pub use cleaner::{count_reading_chars, CleanedLine, LineDeduplicator, DEFAULT_DEDUP_MS};

pub const DEFAULT_WS_URL: &str = "ws://127.0.0.1:2333";
const BACKOFF_SECS: [u64; 4] = [1, 2, 5, 10];

#[derive(Debug, Clone)]
pub enum TexthookSignal {
    Status(TexthookStatusEvent),
    Line { line: CleanedLine, captured_at: DateTime<Utc> },
}

pub type SignalCallback = Arc<dyn Fn(TexthookSignal) + Send + Sync>;

struct ManagerInner {
    url: String,
    dedup_ms: u64,
    status: TexthookStatusEvent,
    /// Monotonically incremented so stale tasks never overwrite newer state.
    generation: u64,
    active_task: Option<JoinHandle<()>>,
    sink: Option<SignalCallback>,
}

/// Controls the background WebSocket client lifecycle.
pub struct TexthookManager {
    inner: Arc<Mutex<ManagerInner>>,
}

impl TexthookManager {
    pub fn new(url: String, dedup_ms: u64) -> Self {
        let clean_url = normalize_ws_url(&url).unwrap_or_else(|_| DEFAULT_WS_URL.to_owned());
        Self {
            inner: Arc::new(Mutex::new(ManagerInner {
                status: TexthookStatusEvent {
                    status: TexthookStatus::Disconnected,
                    url: clean_url.clone(),
                    message: None,
                },
                url: clean_url,
                dedup_ms,
                generation: 0,
                active_task: None,
                sink: None,
            })),
        }
    }

    /// Registers the event callback (called once during Tauri setup or in tests).
    pub fn set_sink(&self, sink: SignalCallback) {
        self.with_inner(|m| m.sink = Some(sink));
    }

    pub fn status(&self) -> TexthookStatusEvent {
        self.with_inner(|m| m.status.clone())
    }

    pub fn is_active(&self) -> bool {
        self.with_inner(|m| m.active_task.is_some())
    }

    /// Starts (or restarts) the WebSocket client loop. Optionally overrides the target URL.
    pub fn connect(&self, url_override: Option<String>) -> AppResult<TexthookStatusEvent> {
        let (url, dedup_ms, generation, sink) = self.with_inner(|m| -> AppResult<_> {
            if let Some(raw) = url_override {
                m.url = normalize_ws_url(&raw)?;
            }
            if let Some(task) = m.active_task.take() {
                task.abort();
            }
            m.generation += 1;
            let status = TexthookStatusEvent {
                status: TexthookStatus::Connecting,
                url: m.url.clone(),
                message: None,
            };
            m.status = status.clone();
            Ok((m.url.clone(), m.dedup_ms, m.generation, m.sink.clone()))
        })?;

        let initial_status = TexthookStatusEvent {
            status: TexthookStatus::Connecting,
            url: url.clone(),
            message: None,
        };
        if let Some(cb) = &sink {
            cb(TexthookSignal::Status(initial_status.clone()));
        }

        let inner = Arc::clone(&self.inner);
        let handle = tokio::spawn(async move {
            run_reconnect_loop(inner, generation, url, dedup_ms).await;
        });

        self.with_inner(|m| {
            if m.generation == generation {
                m.active_task = Some(handle);
            } else {
                handle.abort();
            }
        });

        Ok(initial_status)
    }

    /// Stops any active WebSocket task and transitions to `Disconnected`.
    pub fn disconnect(&self) -> TexthookStatusEvent {
        let (status, sink) = self.with_inner(|m| {
            if let Some(task) = m.active_task.take() {
                task.abort();
            }
            m.generation += 1;
            let status = TexthookStatusEvent {
                status: TexthookStatus::Disconnected,
                url: m.url.clone(),
                message: None,
            };
            m.status = status.clone();
            (status, m.sink.clone())
        });

        if let Some(cb) = sink {
            cb(TexthookSignal::Status(status.clone()));
        }
        status
    }

    /// Updates URL and dedup window at runtime. If already active and the URL or dedup window
    /// changed, reconnects immediately so new settings take effect without restarting.
    pub fn update_config(&self, url: &str, dedup_ms: u64) -> AppResult<()> {
        let clean_url = normalize_ws_url(url)?;
        let should_reconnect = self.with_inner(|m| {
            let changed = m.url != clean_url || m.dedup_ms != dedup_ms;
            m.url = clean_url.clone();
            m.dedup_ms = dedup_ms;
            if m.active_task.is_none() {
                m.status.url = clean_url;
                false
            } else {
                changed
            }
        });

        if should_reconnect {
            let _ = self.connect(None)?;
        }
        Ok(())
    }

    fn with_inner<R>(&self, f: impl FnOnce(&mut ManagerInner) -> R) -> R {
        f(&mut self.inner.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

pub fn normalize_ws_url(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("La URL del WebSocket no puede estar vacía".into()));
    }
    if !trimmed.starts_with("ws://") {
        return Err(AppError::Validation(
            "La URL del texthooker debe comenzar por ws:// (ej. ws://127.0.0.1:2333)".into(),
        ));
    }
    Ok(trimmed.to_owned())
}

fn emit_status_if_current(
    inner: &Arc<Mutex<ManagerInner>>,
    generation: u64,
    status: TexthookStatus,
    url: &str,
    message: Option<String>,
) {
    let payload = TexthookStatusEvent { status, url: url.to_owned(), message };
    let sink = {
        let mut guard = inner.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.generation != generation {
            return;
        }
        guard.status = payload.clone();
        guard.sink.clone()
    };
    if let Some(cb) = sink {
        cb(TexthookSignal::Status(payload));
    }
}

fn emit_line_if_current(
    inner: &Arc<Mutex<ManagerInner>>,
    generation: u64,
    line: CleanedLine,
    captured_at: DateTime<Utc>,
) {
    let sink = {
        let guard = inner.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.generation != generation {
            return;
        }
        guard.sink.clone()
    };
    if let Some(cb) = sink {
        cb(TexthookSignal::Line { line, captured_at });
    }
}

async fn run_reconnect_loop(
    inner: Arc<Mutex<ManagerInner>>,
    generation: u64,
    url: String,
    dedup_ms: u64,
) {
    let mut backoff_idx = 0usize;
    let mut dedup = LineDeduplicator::new(dedup_ms);

    loop {
        if backoff_idx > 0 {
            emit_status_if_current(&inner, generation, TexthookStatus::Connecting, &url, None);
        }

        match tokio_tungstenite::connect_async(&url).await {
            Ok((mut ws_stream, _)) => {
                backoff_idx = 0;
                tracing::info!(%url, "connected to texthooker WebSocket");
                emit_status_if_current(&inner, generation, TexthookStatus::Connected, &url, None);

                while let Some(frame) = ws_stream.next().await {
                    match frame {
                        Ok(Message::Text(text)) => {
                            let now = Utc::now();
                            if let Some(cleaned) = dedup.process(text.as_str(), now) {
                                emit_line_if_current(&inner, generation, cleaned, now);
                            }
                        }
                        Ok(Message::Binary(bytes)) => {
                            if let Ok(text) = std::str::from_utf8(&bytes) {
                                let now = Utc::now();
                                if let Some(cleaned) = dedup.process(text, now) {
                                    emit_line_if_current(&inner, generation, cleaned, now);
                                }
                            }
                        }
                        Ok(Message::Ping(payload)) => {
                            let _ = ws_stream.send(Message::Pong(payload)).await;
                        }
                        Ok(Message::Close(_)) => {
                            tracing::info!(%url, "texthooker WebSocket closed by server");
                            break;
                        }
                        Ok(_) => {}
                        Err(err) => {
                            tracing::warn!(%url, %err, "texthooker WebSocket read error");
                            emit_status_if_current(
                                &inner,
                                generation,
                                TexthookStatus::Error,
                                &url,
                                Some(err.to_string()),
                            );
                            break;
                        }
                    }
                }
            }
            Err(err) => {
                tracing::debug!(%url, %err, "texthooker WebSocket connect failed; backing off");
                emit_status_if_current(
                    &inner,
                    generation,
                    TexthookStatus::Error,
                    &url,
                    Some(format!("Sin conexión con {url}: {err}")),
                );
            }
        }

        let wait_secs = BACKOFF_SECS[backoff_idx.min(BACKOFF_SECS.len() - 1)];
        backoff_idx = (backoff_idx + 1).min(BACKOFF_SECS.len() - 1);
        tokio::time::sleep(Duration::from_secs(wait_secs)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;

    #[tokio::test]
    async fn receives_and_deduplicates_messages_from_local_ws_server() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind loopback");
        let addr = listener.local_addr().unwrap();
        let url = format!("ws://{addr}");

        // Spawn a lightweight local WebSocket server emitting plain, duplicate and JSON frames.
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept tcp");
            let mut ws = tokio_tungstenite::accept_async(stream).await.expect("ws handshake");
            ws.send(Message::Text("「こんにちは！」".into())).await.unwrap();
            // Immediate duplicate should be filtered out by the client.
            ws.send(Message::Text("「こんにちは！」".into())).await.unwrap();
            // JSON envelope from LunaTranslator/extension.
            ws.send(Message::Text(r#"{"sentence":"今日も読書しよう。"}"#.into()))
                .await
                .unwrap();
            // Control JSON without text should be ignored.
            ws.send(Message::Text(r#"{"type":"heartbeat"}"#.into())).await.unwrap();
            let _ = ws.close(None).await;
        });

        let (tx, mut rx) = mpsc::unbounded_channel();
        let manager = TexthookManager::new(url.clone(), 200);
        manager.set_sink(Arc::new(move |sig| {
            let _ = tx.send(sig);
        }));

        manager.connect(None).expect("connect");

        let mut statuses = Vec::new();
        let mut lines = Vec::new();

        let collect = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(sig) = rx.recv().await {
                match sig {
                    TexthookSignal::Status(st) => statuses.push(st.status),
                    TexthookSignal::Line { line, .. } => {
                        lines.push(line);
                        if lines.len() == 2 {
                            break;
                        }
                    }
                }
            }
        })
        .await;

        assert!(collect.is_ok(), "timed out waiting for WS lines; got {lines:?}");
        server.await.unwrap();

        assert!(statuses.contains(&TexthookStatus::Connecting));
        assert!(statuses.contains(&TexthookStatus::Connected));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].content, "「こんにちは！」");
        assert_eq!(lines[0].char_count, 5);
        assert_eq!(lines[1].content, "今日も読書しよう。");
        assert_eq!(lines[1].char_count, 8);

        let disconnected = manager.disconnect();
        assert_eq!(disconnected.status, TexthookStatus::Disconnected);
    }

    #[test]
    fn validates_ws_urls() {
        assert_eq!(normalize_ws_url(" ws://127.0.0.1:2333 ").unwrap(), "ws://127.0.0.1:2333");
        assert!(normalize_ws_url("").is_err());
        assert!(normalize_ws_url("http://127.0.0.1:2333").is_err());
    }
}
