use crate::error::{AppError, AppResult};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    time::Duration,
};
use tauri::{AppHandle, Emitter};

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
    size: u64,
}
fn err(e: impl ToString) -> AppError {
    AppError::Validation(e.to_string())
}

pub async fn install(app: &AppHandle, dir: &Path, arch: &str, port: u16) -> AppResult<()> {
    let base = dir.parent().unwrap();
    fs::create_dir_all(base)?;
    let client = reqwest::Client::builder()
        .user_agent("Kotozumi")
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(err)?;
    let cache = base.join("release.json");
    let cached = fs::metadata(&cache)
        .ok()
        .and_then(|m| m.modified().ok()?.elapsed().ok())
        .filter(|age| age.as_secs() < 1800)
        .and_then(|_| fs::read(&cache).ok())
        .and_then(|b| serde_json::from_slice(&b).ok());
    let release: Release = if let Some(r) = cached {
        r
    } else {
        let data = client
            .get("https://api.github.com/repos/HIllya51/LunaTranslator/releases/latest")
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(err)?
            .bytes()
            .await
            .map_err(err)?;
        let release = serde_json::from_slice(&data).map_err(err)?;
        fs::write(cache, data)?;
        release
    };
    let names = if arch == "x86" {
        ["LunaTranslator_x86.zip", "LunaTranslator_x86_winxp.zip"]
    } else {
        ["LunaTranslator_x64.zip", "LunaTranslator.zip"]
    };
    let asset = names
        .iter()
        .find_map(|name| release.assets.iter().find(|a| a.name == *name))
        .ok_or_else(|| err("Missing LunaTranslator asset"))?;
    if !asset
        .browser_download_url
        .starts_with("https://github.com/HIllya51/LunaTranslator/releases/download/")
        || asset.size == 0
        || asset.size > 512 * 1024 * 1024
    {
        return Err(err("Invalid asset"));
    }
    let mut response = client
        .get(&asset.browser_download_url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(err)?;
    let mut archive = tempfile::tempfile_in(base)?;
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut last = 0;
    while let Some(chunk) = response.chunk().await.map_err(err)? {
        total += chunk.len() as u64;
        if total > asset.size {
            return Err(err("Oversized asset"));
        }
        archive.write_all(&chunk)?;
        hash.update(&chunk);
        let progress = total * 95 / asset.size;
        if progress > last {
            last = progress;
            let _ = app.emit("hooker:install-progress", (arch, progress));
        }
    }
    if total != asset.size
        || asset.digest.as_deref() != Some(&format!("sha256:{:x}", hash.finalize()))
    {
        return Err(err("SHA-256 mismatch"));
    }
    let dest = dir.to_owned();
    let arch = arch.to_owned();
    tokio::task::spawn_blocking(move || unpack(archive, &dest, &arch, port))
        .await
        .map_err(err)??;
    Ok(())
}
fn unpack(file: fs::File, dest: &Path, arch: &str, port: u16) -> AppResult<()> {
    let stage = tempfile::tempdir_in(dest.parent().unwrap())?;
    let mut zip = zip::ZipArchive::new(file).map_err(err)?;
    let mut remaining = 2_000_000_000u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(err)?;
        let path = entry
            .enclosed_name()
            .ok_or_else(|| err("Invalid ZIP entry"))?;
        if entry.is_symlink() || path.to_string_lossy().contains(':') {
            return Err(err("Invalid ZIP link"));
        }
        if entry.is_dir() {
            continue;
        }
        let out = stage.path().join(path);
        fs::create_dir_all(out.parent().unwrap())?;
        remaining = remaining
            .checked_sub(entry.size())
            .ok_or_else(|| err("Oversized ZIP"))?;
        let expected = entry.size();
        let mut bounded = std::io::Read::take(&mut entry, expected + 1);
        if io::copy(&mut bounded, &mut fs::File::create(out)?)? != expected {
            return Err(err("Invalid ZIP entry size"));
        }
    }
    let fresh = fs::read_dir(stage.path())?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.join("LunaTranslator.exe").is_file())
        .ok_or_else(|| err("Missing LunaTranslator.exe"))?;
    if crate::games::pe::detect(fresh.join("LunaTranslator.exe")) != arch {
        return Err(err("Architecture mismatch"));
    }
    let old = stage.path().join("previous");
    let existing = dest.exists();
    if existing {
        let user = dest.join("userconfig");
        if user.exists() {
            copy_dir(&user, &fresh.join("userconfig"))?
        }
    }
    super::config::configure(&fresh, port, None)?;
    if existing {
        fs::rename(dest, &old)?
    }
    if let Err(e) = fs::rename(fresh, dest) {
        if existing && fs::rename(&old, dest).is_err() {
            let _ = stage.keep();
        }
        return Err(e.into());
    }
    Ok(())
}
fn copy_dir(src: &Path, dest: &Path) -> io::Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
        let e = entry?;
        let out = dest.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &out)?
        } else if e.file_type()?.is_file() {
            fs::copy(e.path(), out)?;
        }
    }
    Ok(())
}
#[test]
#[ignore = "requires official archives via KOTO_LUNA_X64 and KOTO_LUNA_X86"]
fn official_archives() {
    let tmp = tempfile::tempdir().unwrap();
    for arch in ["x64", "x86"] {
        let path = std::env::var(format!("KOTO_LUNA_{}", arch.to_uppercase())).unwrap();
        unpack(
            fs::File::open(path).unwrap(),
            &tmp.path().join(arch),
            arch,
            2333,
        )
        .unwrap();
    }
}
