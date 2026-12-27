//! Local cover cache: `app_data_dir/covers/{vn_id}.{ext}`, served via the asset protocol.

use std::io;
use std::path::{Path, PathBuf};

const KNOWN_EXTENSIONS: [&str; 5] = ["jpg", "png", "webp", "gif", "avif"];

/// Picks a file extension from the MIME type, falling back to the URL, then `jpg`.
pub fn extension_for(content_type: Option<&str>, url: &str) -> &'static str {
    let from_mime = content_type.and_then(|ct| {
        match ct.split(';').next()?.trim().to_ascii_lowercase().as_str() {
            "image/jpeg" | "image/jpg" | "image/pjpeg" => Some("jpg"),
            "image/png" => Some("png"),
            "image/webp" => Some("webp"),
            "image/gif" => Some("gif"),
            "image/avif" => Some("avif"),
            _ => None,
        }
    });
    from_mime
        .or_else(|| {
            let path = url.split(['?', '#']).next()?;
            let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
            let ext = if ext == "jpeg" { "jpg".to_owned() } else { ext };
            KNOWN_EXTENSIONS.into_iter().find(|k| *k == ext)
        })
        .unwrap_or("jpg")
}

pub fn is_image_content_type(content_type: Option<&str>) -> bool {
    content_type.is_none_or(|ct| {
        let ct = ct.trim().to_ascii_lowercase();
        ct.starts_with("image/") || ct.starts_with("application/octet-stream")
    })
}

/// Writes the cover, replacing any previous file for the same VN (any extension).
pub async fn save_cover(dir: &Path, vn_id: i64, bytes: &[u8], ext: &str) -> io::Result<PathBuf> {
    tokio::fs::create_dir_all(dir).await?;
    remove_covers(dir, vn_id).await?;
    let path = dir.join(format!("{vn_id}.{ext}"));
    let tmp = dir.join(format!("{vn_id}.{ext}.part"));
    tokio::fs::write(&tmp, bytes).await?;
    tokio::fs::rename(&tmp, &path).await?;
    Ok(path)
}

pub async fn remove_covers(dir: &Path, vn_id: i64) -> io::Result<()> {
    for ext in KNOWN_EXTENSIONS {
        match tokio::fs::remove_file(dir.join(format!("{vn_id}.{ext}"))).await {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_extensions() {
        assert_eq!(extension_for(Some("image/png"), "x.jpg"), "png");
        assert_eq!(extension_for(Some("image/jpeg; charset=binary"), ""), "jpg");
        assert_eq!(extension_for(None, "https://cdn.jiten.moe/1/cover.webp?v=2"), "webp");
        assert_eq!(extension_for(None, "https://cdn.jiten.moe/1/cover.JPEG"), "jpg");
        assert_eq!(extension_for(Some("text/html"), "https://x/y"), "jpg");
        assert!(!is_image_content_type(Some("text/html")));
        assert!(is_image_content_type(None));
    }

    #[tokio::test]
    async fn saves_and_replaces_covers() {
        let dir = std::env::temp_dir().join(format!("kotozumi-covers-{}", std::process::id()));
        let png = save_cover(&dir, 1, b"png", "png").await.unwrap();
        assert!(png.exists());
        let jpg = save_cover(&dir, 1, b"jpg", "jpg").await.unwrap();
        assert!(jpg.exists() && !png.exists());
        remove_covers(&dir, 1).await.unwrap();
        assert!(!jpg.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
