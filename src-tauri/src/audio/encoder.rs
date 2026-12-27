use std::{process::Stdio, time::Duration};
use tokio::{io::AsyncWriteExt, process::Command, time::timeout};

fn wav(raw: &[u8], channels: u16) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(raw.len() + 44);
    bytes.extend(b"RIFF");
    bytes.extend((36 + raw.len() as u32).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(channels.to_le_bytes());
    bytes.extend(48000u32.to_le_bytes());
    bytes.extend((96000 * channels as u32).to_le_bytes());
    bytes.extend((2 * channels).to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((raw.len() as u32).to_le_bytes());
    bytes.extend(raw);
    bytes
}
pub async fn opus_available() -> bool {
    timeout(
        Duration::from_secs(2),
        Command::new("ffmpeg")
            .args(["-hide_banner", "-encoders"])
            .kill_on_drop(true)
            .output(),
    )
    .await
    .is_ok_and(|r| {
        r.is_ok_and(|out| {
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("libopus")
        })
    })
}
async fn opus(raw: &[u8], channels: u16) -> Option<Vec<u8>> {
    let mut child = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "s16le",
            "-ar",
            "48000",
            "-ac",
            &channels.to_string(),
            "-i",
            "pipe:0",
            "-c:a",
            "libopus",
            "-b:a",
            "48k",
            "-f",
            "ogg",
            "pipe:1",
        ])
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let (_, out) = tokio::try_join!(
        async move {
            stdin.write_all(raw).await?;
            drop(stdin);
            Ok(())
        },
        child.wait_with_output()
    )
    .ok()?;
    (out.status.success() && out.stdout.starts_with(b"OggS")).then_some(out.stdout)
}
pub async fn encode(samples: Vec<i16>, channels: u16) -> (Vec<u8>, &'static str) {
    let raw: Vec<_> = samples.into_iter().flat_map(i16::to_le_bytes).collect();
    match timeout(Duration::from_secs(4), opus(&raw, channels)).await {
        Ok(Some(bytes)) => (bytes, "ogg"),
        _ => (wav(&raw, channels), "wav"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pcm_wave_header() {
        let w = wav(&[1, 0, 2, 0], 2);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(&w[24..28], &48000u32.to_le_bytes());
        assert_eq!(&w[36..44], b"data\x04\0\0\0");
        assert_eq!(w.len(), 48);
    }
    #[tokio::test]
    async fn installed_opus() {
        if opus_available().await {
            let (b, ext) = encode(vec![0; 4800], 1).await;
            assert_eq!(ext, "ogg");
            assert!(b.windows(8).any(|s| s == b"OpusHead"));
        }
    }
}
