pub mod encoder;
pub mod ring_buffer;

use crate::{mining::Settings, platform::capture::Target, state::AppState};
use chrono::{DateTime, Utc};
use ring_buffer::AudioRingBuffer;
use serde::Serialize;
use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    pub active: bool,
    pub buffered_ms: usize,
    source: String,
    pinned: Option<String>,
}
#[derive(Default)]
pub struct Recorder(Mutex<Inner>);
#[derive(Default)]
struct Inner {
    enabled: Option<bool>,
    pinned: Option<(Option<i64>, String)>,
    ring: Option<AudioRingBuffer>,
    session: Option<i64>,
    source: String,
    last: Option<Instant>,
    generation: u64,
}
impl Recorder {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn configure(&self, enabled: Option<bool>, pin: Option<(Option<i64>, Option<String>)>) {
        let mut s = self.lock();
        if pin.is_some() {
            s.pinned = pin.and_then(|(vn, id)| id.map(|id| (vn, id)))
        } else {
            s.enabled = enabled
        }
        s.generation += 1;
        s.ring = None;
        s.last = None;
        s.source.clear();
    }
    pub fn pinned(&self, vn: Option<i64>) -> Option<String> {
        self.lock()
            .pinned
            .as_ref()
            .filter(|(id, _)| *id == vn)
            .map(|(_, key)| key.clone())
    }
    pub fn status(&self, settings: &Settings, vn: Option<i64>) -> Status {
        let pinned = self.pinned(vn);
        let s = self.lock();
        Status {
            enabled: s.enabled.unwrap_or(settings.audio && vn.is_some()),
            active: s.last.is_some_and(|t| t.elapsed() < Duration::from_secs(2)),
            buffered_ms: s.ring.as_ref().map_or(0, AudioRingBuffer::duration_ms),
            source: s.source.clone(),
            pinned,
        }
    }
    pub fn clip(
        &self,
        session: Option<i64>,
        at: DateTime<Utc>,
        next: Option<DateTime<Utc>>,
        cfg: &Settings,
    ) -> Vec<i16> {
        let s = self.lock();
        if s.session != session {
            return vec![];
        }
        let Some(ring) = &s.ring else { return vec![] };
        if cfg.channels != ring.channels {
            return vec![];
        }
        let next =
            next.filter(|t| *t >= at && (*t - at).num_milliseconds() <= cfg.max_duration_ms as i64);
        ring.slice_window(
            at,
            next.unwrap_or_else(Utc::now),
            cfg.pre_pad_ms,
            if next.is_some() { 0 } else { cfg.post_pad_ms },
            cfg.max_duration_ms,
        )
    }
}
pub async fn target(st: &AppState, vn: Option<i64>, cfg: &Settings) -> Target {
    let game = if let Some(id) = vn {
        st.repo.get_vn(id).await.ok().flatten()
    } else {
        None
    };
    Target {
        pid: vn.and_then(|id| st.sessions.get(id)).and_then(|g| g.pid),
        title: game.as_ref().map(|g| g.title.clone()).unwrap_or_default(),
        exe: game
            .and_then(|g| {
                std::path::Path::new(&g.exe_path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_default(),
        pinned: st.recorder.pinned(vn),
        manual: cfg.window_title.clone(),
        fallback: cfg.fallback,
        ocr_band: None,
    }
}

pub async fn supervise(app: AppHandle) {
    let st = app.state::<AppState>();
    loop {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let snapshot = st.telemetry.snapshot();
        let session = snapshot.session_id;
        let settings = st
            .mining
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let generation = {
            let mut s = st.recorder.lock();
            if s.session != session {
                s.ring = None;
                s.last = None;
                s.source.clear();
                s.session = session;
            }
            if session.is_none() && app.get_webview_window("reader").is_none() {
                s.enabled = None;
                s.ring = None;
                s.last = None;
                s.source.clear();
            }
            if !s.enabled.unwrap_or(settings.audio)
                || (session.is_none() && s.enabled != Some(true))
            {
                continue;
            }
            if s.ring.is_none() {
                s.ring = Some(AudioRingBuffer::new(
                    settings.audio_buffer_secs,
                    settings.channels,
                ))
            }
            s.generation
        };
        let target = target(&st, snapshot.vn_id, &settings).await;
        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        let capture = st
            .platform
            .record(&target, settings.channels, settings.monitor, tx);
        tokio::pin!(capture);
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        let mut retry = false;
        loop {
            tokio::select! {
                biased;
                _=tick.tick()=>{
                    if st.telemetry.snapshot().session_id!=session || st.recorder.lock().generation!=generation || (session.is_none()&&app.get_webview_window("reader").is_none()){break}
                }
                result=&mut capture=>{
                    let mut s=st.recorder.lock();
                    if s.generation==generation{
                        s.last=None;
                        retry=result.is_err();
                        s.source=result.err().unwrap_or_else(||"Esperando señal".into());
                    }
                    break
                }
                Some((samples,label))=rx.recv()=>{
                    let mut s=st.recorder.lock();
                    if s.generation!=generation{break}
                    if let Some(r)=&mut s.ring{r.push(Utc::now(),&samples)}
                    s.last=Some(Instant::now());s.source=label.into();
                }
            }
        }
        if retry {
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
}

/// Short-lived preview for Settings, including when there is no active session.
/// Dropping the capture future closes the pipe or the WASAPI receiver.
pub async fn probe(st: &AppState, vn: Option<i64>, cfg: &Settings) -> (usize, String) {
    let target = target(st, vn, cfg).await;
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    let task = st.platform.record(&target, cfg.channels, cfg.monitor, tx);
    tokio::pin!(task);
    let deadline = tokio::time::sleep(Duration::from_secs(3));
    tokio::pin!(deadline);
    let mut n = 0;
    let mut source = String::from("Sin señal de audio");
    let mut signal = false;
    loop {
        tokio::select! {
            _=&mut deadline=>break,
            res=&mut task=>{if let Err(e)=res{source=e}break},
            Some((samples,label))=rx.recv()=>{
                n+=samples.len();
                signal|=samples.iter().any(|&x|x!=0);
                source=label.into();
                if n>=48000*cfg.channels as usize{break}
            }
        }
    }
    if n > 0 && !signal {
        source.push_str(" · silencio")
    }
    (n / cfg.channels as usize / 48, source)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clips_end_at_next_line_and_never_cross_sessions() {
        let recorder = Recorder::default();
        let mut ring = AudioRingBuffer::new(3, 1);
        let now = Utc::now();
        ring.push(now, &vec![42; 96000]);
        {
            let mut s = recorder.lock();
            s.session = Some(7);
            s.ring = Some(ring);
        }
        let start = now - chrono::Duration::milliseconds(1000);
        let next = Some(start + chrono::Duration::milliseconds(500));
        let cfg = Settings::default();
        assert_eq!(
            recorder.clip(Some(7), start, next, &cfg).len(),
            (300 + 500) * 48
        );
        assert!(recorder.clip(Some(8), start, next, &cfg).is_empty());
        recorder.configure(Some(false), None);
        assert!(recorder.clip(Some(7), start, next, &cfg).is_empty());
    }
}
