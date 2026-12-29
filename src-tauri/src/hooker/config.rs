use serde_json::{json, Value};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Unsupported LunaTranslator configuration",
    )
}
fn atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or_else(invalid)?)?;
    tmp.write_all(data)?;
    tmp.persist(path)?;
    Ok(())
}
fn merge_missing(user: &mut Value, default: &Value) {
    if let (Some(obj), Some(defaults)) = (user.as_object_mut(), default.as_object()) {
        for (k, v) in defaults {
            merge_missing(obj.entry(k).or_insert_with(|| v.clone()), v)
        }
    }
}

pub fn configure(root: &Path, port: u16, language: Option<&str>) -> io::Result<()> {
    let src = root.join("LunaTranslator");
    let defaults: Value =
        serde_json::from_slice(&fs::read(src.join("defaultconfig/config.json"))?)?;
    // The shipped v12 defaults omit the TCP keys. Validate them against the bundled entry point.
    let entry = fs::read_to_string(src.join("LunaTranslator.py"))?;
    if !["networktcpenable", "networktcpport"]
        .iter()
        .all(|k| defaults.get(k).is_some() || entry.contains(k))
        || !defaults["sourcestatus2"]["texthook"]["use"].is_boolean()
        || !defaults["fanyi"].is_object()
        || !fs::read_to_string(src.join("network/server/servicecollection.py"))?
            .contains("/api/ws/text/origin")
    {
        return Err(invalid());
    }
    // Some releases expose the entire HTTP service on the LAN. Restrict only our managed copy.
    let server = src.join("network/server/tcpservice.py");
    let code = fs::read_to_string(&server)?;
    let local = code
        .replace("bind((\"0.0.0.0\", port))", "bind((\"127.0.0.1\", port))")
        .replace("bind(('0.0.0.0', port))", "bind(('127.0.0.1', port))");
    if !local
        .replace('\'', "\"")
        .contains("bind((\"127.0.0.1\", port))")
    {
        return Err(invalid());
    }
    if code != local {
        atomic(&server, local.as_bytes())?
    }
    let dir = root.join("userconfig");
    fs::create_dir_all(&dir)?;
    let path = dir.join("config.json");
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let mut cfg = if text.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&text)?
    };
    if !cfg.is_object() {
        return Err(invalid());
    }
    merge_missing(&mut cfg, &defaults);
    if let Some(lang @ ("es" | "en" | "ja")) = language {
        cfg["languageuse2"] = json!(lang);
    }
    // Only the managed installer should update the server, preserving its loopback binding.
    if fs::read_to_string(src.join("myutils/updater.py")).is_ok_and(|s| s.contains("autoupdate")) {
        cfg["autoupdate"] = json!(false);
    }
    cfg["networktcpenable"] = json!(true);
    cfg["networktcpport"] = json!(port);
    if let Some(paths) = cfg["network_service_disabled_paths"].as_array_mut() {
        paths.retain(|p| p != "/api/ws/text/origin")
    }
    for group in ["sourcestatus2", "fanyi"] {
        for (key, option) in cfg[group].as_object_mut().ok_or_else(invalid)? {
            if option.get("use").is_some() {
                option["use"] = json!(group == "sourcestatus2" && key == "texthook")
            }
        }
    }
    atomic(&path, &serde_json::to_vec_pretty(&cfg)?)
}

#[test]
fn preserves_user_config_and_accepts_missing_and_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let src = root.join("LunaTranslator");
    fs::create_dir_all(src.join("defaultconfig")).unwrap();
    fs::create_dir_all(src.join("network/server")).unwrap();
    fs::write(src.join("defaultconfig/config.json"),r#"{"sourcestatus2":{"texthook":{"use":false},"ocr":{"use":true}},"fanyi":{"test":{"use":true}}}"#).unwrap();
    fs::write(
        src.join("LunaTranslator.py"),
        "networktcpenable networktcpport",
    )
    .unwrap();
    fs::write(
        src.join("network/server/servicecollection.py"),
        "/api/ws/text/origin",
    )
    .unwrap();
    fs::write(
        src.join("network/server/tcpservice.py"),
        "socket.bind(('0.0.0.0', port))",
    )
    .unwrap();
    configure(root, 2333, Some("es")).unwrap();
    let file = root.join("userconfig/config.json");
    for text in ["", r#"{"theme":"custom","fanyi":{"test":{"other":1}}}"#] {
        fs::write(&file, text).unwrap();
        configure(root, 2333, Some("es")).unwrap();
        let cfg: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(cfg["networktcpport"], 2333);
        assert_eq!(cfg["languageuse2"], "es");
        assert_eq!(cfg["networktcpenable"], true);
        assert_eq!(cfg["sourcestatus2"]["texthook"]["use"], true);
        assert_eq!(cfg["fanyi"]["test"]["use"], false);
        if !text.is_empty() {
            assert_eq!(cfg["theme"], "custom");
            assert_eq!(cfg["fanyi"]["test"]["other"], 1)
        }
    }
}
