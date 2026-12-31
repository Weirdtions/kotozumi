use super::{capture::*, LinuxRuntime};
use image::DynamicImage;
use std::{process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

async fn output(bin: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = timeout(
        Duration::from_secs(2),
        Command::new(bin).args(args).kill_on_drop(true).output(),
    )
    .await
    .map_err(|_| format!("{bin} no respondió"))?
    .map_err(|e| format!("{bin}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{bin} no disponible en esta sesión"));
    }
    Ok(out.stdout)
}
fn descendant(mut pid: u32, parent: u32) -> bool {
    for _ in 0..64 {
        if pid <= 1 {
            return false;
        }
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
            return false;
        };
        let Some(ppid) = stat
            .rsplit_once(')')
            .and_then(|(_, s)| s.split_whitespace().nth(1)?.parse().ok())
        else {
            return false;
        };
        if ppid == parent {
            return true;
        }
        pid = ppid;
    }
    false
}
fn parse_windows(bytes: &[u8]) -> Result<Vec<Window>, String> {
    let mut wins: Vec<Window> = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    wins.retain(|w| {
        !w.hidden
            && !w.title.starts_with("Kotozumi")
            && w.pid != std::process::id()
            && w.size.iter().all(|&v| v > 0)
    });
    Ok(wins)
}
async fn node(pid: u32) -> Option<String> {
    let data = output("pw-dump", &[]).await.ok()?;
    let nodes: serde_json::Value = serde_json::from_slice(&data).ok()?;
    stream_serial(nodes.as_array()?, pid)
}
fn stream_serial(nodes: &[serde_json::Value], pid: u32) -> Option<String> {
    nodes.iter().find_map(|n| {
        let p = &n["info"]["props"];
        if p["media.class"] != "Stream/Output/Audio" {
            return None;
        }
        // Native PipeWire clients often publish their PID only on the
        // client object. Pulse clients usually put it on the stream itself.
        let owner = if p["application.process.id"].is_null() {
            let client = p["client.id"].as_u64()?;
            &nodes.iter().find(|o| o["id"].as_u64() == Some(client))?["info"]["props"]
        } else {
            p
        };
        let id = owner["application.process.id"]
            .to_string()
            .trim_matches('"')
            .parse()
            .ok()?;
        if pid != id && !descendant(id, pid) {
            return None;
        }
        // Recent pw-record versions accept an object serial or a node name.
        p["object.serial"]
            .as_u64()
            .or_else(|| n["id"].as_u64())
            .map(|x| x.to_string())
    })
}
async fn pump(
    mut cmd: Command,
    channels: u16,
    tx: &Feed,
    label: &'static str,
) -> Result<(), String> {
    let mut child = cmd
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stream = child.stdout.take().ok_or("Sin salida PCM")?;
    let mut buf = vec![0; 960 * channels as usize * 2];
    loop {
        timeout(Duration::from_secs(3), stream.read_exact(&mut buf))
            .await
            .map_err(|_| "Sin señal de audio")?
            .map_err(|e| e.to_string())?;
        let samples = buf
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| i16::from_le_bytes([p[0], p[1]]))
            .collect();
        if tx.send((samples, label)).await.is_err() {
            return Ok(());
        }
    }
}
async fn audio_node(rt: &LinuxRuntime, target: &Target) -> Option<String> {
    if target.pinned.is_none() {
        if let Some(pid) = target.pid {
            if let Some(serial) = node(pid).await {
                return Some(serial);
            }
        }
    }
    // Some Wine launchers reparent the game; the visible client can still
    // identify its audio stream after the original PID is no longer useful.
    let w = select(&rt.windows().await.ok()?, target, descendant).ok()?;
    node(w.pid).await
}

#[async_trait::async_trait]
impl Capture for LinuxRuntime {
    async fn windows(&self) -> Result<Vec<Window>, String> {
        parse_windows(&output("hyprctl", &["clients", "-j"]).await?)
    }
    async fn ocr_window(&self, target: &Target) -> Result<String, String> {
        let w = select(&self.windows().await?, target, descendant).map_err(|_| "window")?;
        if w.focus_history_id != Some(0) || w.visible == Some(false) {
            return Err("focus".into());
        }
        Ok(w.id)
    }
    async fn screenshot(&self, target: &Target) -> Result<DynamicImage, String> {
        let w = select(&self.windows().await?, target, descendant)?;
        let mut w = w;
        if let Some((top, bottom)) = target.ocr_band {
            if w.focus_history_id != Some(0) || w.visible == Some(false) {
                return Err("focus".into());
            }
            let [width, height] = w.size;
            let y = height * top as i32 / 100;
            w.at[1] += y;
            w.size = [width, height * bottom as i32 / 100 - y];
        }
        if w.visible == Some(false) {
            return Err("La ventana de la VN no está visible en Hyprland".into());
        }
        let geometry = format!("{},{} {}x{}", w.at[0], w.at[1], w.size[0], w.size[1]);
        // OCR consumes RGB directly. Avoid a PNG encode/decode on each scan.
        let bytes = if target.ocr_band.is_some() {
            output("grim", &["-t", "ppm", "-g", &geometry, "-"]).await?
        } else {
            output("grim", &["-l", "1", "-g", &geometry, "-"]).await?
        };
        if target.ocr_band.is_some() {
            let focused: Window =
                serde_json::from_slice(&output("hyprctl", &["activewindow", "-j"]).await?)
                    .map_err(|_| "focus")?;
            if focused.id != w.id {
                return Err("focus".into());
            }
        }
        tokio::task::spawn_blocking(move || {
            let mut img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
            if let Some(rgb) = img.as_mut_rgb8() {
                super::overlay::clean_capture(rgb, w.at, w.size);
            }
            Ok(img)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    async fn record(
        &self,
        target: &Target,
        channels: u16,
        monitor: bool,
        tx: Feed,
    ) -> Result<(), String> {
        let serial = audio_node(self, target).await;
        if let Some(serial) = serial {
            let mut cmd = Command::new("pw-record");
            cmd.args([
                "--raw",
                "--rate",
                "48000",
                "--format",
                "s16",
                "--channels",
                &channels.to_string(),
                "--target",
                &serial,
                "-P",
                "{ node.dont-fallback = true node.dont-reconnect = true }",
                "-",
            ]);
            let res = pump(cmd, channels, &tx, "PipeWire · VN").await;
            if !monitor || res.is_ok() {
                return res;
            }
        }
        if !monitor {
            return Err("Esperando el flujo de audio de la VN".into());
        }
        let mut cmd = Command::new("parec");
        cmd.args([
            "--raw",
            "--format=s16le",
            "--rate=48000",
            "--device=@DEFAULT_MONITOR@",
            &format!("--channels={channels}"),
        ]);
        // The game may start playing after the initial lookup. Stop using
        // the whole output as soon as its isolated stream appears.
        tokio::select! {
            result=pump(cmd,channels,&tx,"Monitor · sistema")=>result,
            _=async{
                loop{
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    if audio_node(self,target).await.is_some(){break}
                }
            }=>Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_pipewire_client_and_pulse_stream() {
        let objects = serde_json::json!([
            {"id":1,"info":{"props":{"application.process.id":101}}},
            {"id":5,"info":{"props":{"client.id":1,"media.class":"Stream/Output/Audio","object.serial":83}}},
            {"id":6,"info":{"props":{"application.process.id":"102","media.class":"Stream/Output/Audio","object.serial":84}}}
        ]);
        let nodes = objects.as_array().unwrap();
        assert_eq!(stream_serial(nodes, 101).as_deref(), Some("83"));
        assert_eq!(stream_serial(nodes, 102).as_deref(), Some("84"));
    }
    #[test]
    fn wine_child_title_pin_and_focus() {
        let w=parse_windows(br#"[{"address":"0x1","pid":31,"title":"Novel","class":"game.exe","at":[-120,40],"size":[640,480],"focusHistoryID":1},{"address":"0x2","pid":62,"title":"Wine","size":[800,600],"focusHistoryID":2},{"pid":55,"title":"Kotozumi Reader","size":[420,900]}]"#).unwrap();
        let mut t = Target {
            pid: Some(45),
            manual: "novel".into(),
            ..Default::default()
        };
        assert_eq!(select(&w, &t, |c, p| c == 62 && p == 45).unwrap().pid, 62);
        assert_eq!(select(&w, &t, |_, _| false).unwrap().at, [-120, 40]);
        t.manual.clear();
        assert!(select(&w, &t, |_, _| false).is_err());
        t.fallback = true;
        assert_eq!(select(&w, &t, |_, _| false).unwrap().pid, 31);
        t.pinned = Some("0x2".into());
        assert_eq!(select(&w, &t, |_, _| false).unwrap().pid, 62);
    }
}
