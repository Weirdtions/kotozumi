use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub app_id: u32,
    pub name: String,
    pub install_dir: PathBuf,
    pub executables: Vec<PathBuf>,
    pub prefix: Option<PathBuf>,
    pub prefix_exists: bool,
    pub proton: Option<PathBuf>,
    pub steam_root: PathBuf,
}

#[derive(Default)]
struct Node {
    value: String,
    children: BTreeMap<String, Node>,
}
impl Node {
    fn get(&self, key: &str) -> Option<&Node> {
        self.children.get(&key.to_ascii_lowercase())
    }
    fn text(&self, key: &str) -> Option<&str> {
        self.get(key)
            .map(|v| v.value.as_str())
            .filter(|v| !v.is_empty())
    }
    fn find(&self, key: &str) -> Option<&Node> {
        self.get(key)
            .or_else(|| self.children.values().find_map(|n| n.find(key)))
    }
    fn read(path: PathBuf) -> Self {
        let Ok(s) = fs::read_to_string(path) else {
            return Self::default();
        };
        // Valve KeyValues allows comments, bare values and escaped Windows paths.
        static TOKENS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r#"//[^\n]*|"(?:\\.|[^"\\])*"|[{}]|[^\s"{}]+"#).unwrap()
        });
        let mut tokens = TOKENS
            .find_iter(s.trim_start_matches('\u{feff}'))
            .map(|m| m.as_str())
            .filter(|s| !s.starts_with("//"));
        Self::parse(&mut tokens, 0).unwrap_or_default()
    }
    fn parse<'a>(tokens: &mut impl Iterator<Item = &'a str>, depth: usize) -> Option<Self> {
        if depth > 48 {
            return None;
        }
        let mut node = Self::default();
        while let Some(k) = tokens.next() {
            if k == "}" {
                return Some(node);
            }
            let v = tokens.next()?;
            let child = if v == "{" {
                Self::parse(tokens, depth + 1)?
            } else {
                Self {
                    value: v
                        .trim_matches('"')
                        .replace("\\\\", "\\")
                        .replace("\\\"", "\""),
                    ..Default::default()
                }
            };
            node.children
                .insert(k.trim_matches('"').to_ascii_lowercase(), child);
        }
        (depth == 0).then_some(node)
    }
}
fn files(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
}
fn candidates(dir: &Path, out: &mut Vec<PathBuf>, depth: u8) {
    for p in files(dir) {
        if p.is_symlink() {
            continue;
        }
        if p.is_dir() {
            if depth < 8 {
                candidates(&p, out, depth + 1)
            }
            continue;
        }
        let name = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if name.ends_with(".exe")
            && ![
                "unins",
                "crashhandler",
                "redist",
                "setup.exe",
                "dxsetup",
                "unitycrash",
            ]
            .iter()
            .any(|s| name.contains(s))
        {
            out.push(p)
        }
    }
}
fn normalize(s: &str) -> String {
    s.to_ascii_lowercase().replace([' ', '_', '-', '.'], "")
}
fn choose(tools: &[PathBuf], mapping: Option<&Node>, id: &str, pfx: &Path) -> Option<PathBuf> {
    let mapped = [id, "0"].into_iter().find_map(|k| {
        let n = mapping?.get(k)?;
        n.text("name").or_else(|| n.text("compat_tool"))
    });
    let version = fs::read_to_string(pfx.parent()?.join("version")).unwrap_or_default();
    // Proton's prefix version (e.g. 11.0-100) is shared by stable and Experimental.
    // config_info records the actual installation. Only match tools we discovered.
    let info = fs::read_to_string(pfx.parent()?.join("config_info")).unwrap_or_default();
    let mut best = None;
    for tool in tools {
        let folder = tool.parent()?;
        let name = normalize(&folder.file_name()?.to_string_lossy());
        let vdf = Node::read(folder.join("compatibilitytool.vdf"));
        let exact = mapped.is_some_and(|m| {
            vdf.find(m).is_some()
                || name == normalize(m)
                || (normalize(m).starts_with("proton") && name == format!("{}0", normalize(m)))
                || (m == "proton_experimental" && name.contains("experimental"))
        });
        let version_match = !version.trim().is_empty()
            && fs::read_to_string(folder.join("version")).is_ok_and(|s| s.trim() == version.trim());
        let number = name
            .trim_start_matches("proton")
            .parse::<u32>()
            .unwrap_or_default();
        let used = info.lines().any(|line| Path::new(line).starts_with(folder));
        let score = (used, exact, version_match, number, tool);
        best = Some(best.map_or(score, |old| std::cmp::max(old, score)));
    }
    best.map(|(_, _, _, _, p)| p.clone())
}

pub fn scan(roots: Vec<PathBuf>, linux: bool, only: Option<u32>) -> Vec<Game> {
    let mut games = BTreeMap::new();
    for root in roots.into_iter().filter(|r| r.is_dir()) {
        let folders = Node::read(root.join("steamapps/libraryfolders.vdf"));
        let mut libs = vec![root.clone()];
        if let Some(list) = folders.get("libraryfolders") {
            for (k, v) in &list.children {
                if k.parse::<u32>().is_ok() {
                    libs.push(PathBuf::from(v.text("path").unwrap_or(&v.value)))
                }
            }
        }
        libs.retain(|l| l.is_absolute());
        libs.sort();
        libs.dedup();
        let config = Node::read(root.join("config/config.vdf"));
        let mut tools = vec![];
        if linux {
            for lib in &libs {
                for dir in [
                    lib.join("steamapps/common"),
                    lib.join("compatibilitytools.d"),
                ] {
                    tools.extend(
                        files(&dir)
                            .filter(|p| {
                                dir.ends_with("compatibilitytools.d")
                                    || p.file_name().is_some_and(|n| {
                                        n.to_string_lossy()
                                            .to_ascii_lowercase()
                                            .starts_with("proton")
                                    })
                            })
                            .map(|p| p.join("proton"))
                            .filter(|p| p.is_file()),
                    );
                }
            }
        }
        for lib in &libs {
            let apps = lib.join("steamapps");
            for manifest in files(&apps) {
                let Some(id) = manifest
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|s| s.strip_prefix("appmanifest_"))
                    .and_then(|s| s.strip_suffix(".acf"))
                    .and_then(|s| s.parse::<u32>().ok())
                else {
                    continue;
                };
                if only.is_some_and(|i| id != i) || games.contains_key(&id) {
                    continue;
                }
                let acf = Node::read(manifest);
                let Some(state) = acf.get("appstate") else {
                    continue;
                };
                let (Some(name), Some(dir)) = (state.text("name"), state.text("installdir")) else {
                    continue;
                };
                if [
                    "proton ",
                    "proton-",
                    "steam linux runtime",
                    "steamworks common redistributables",
                ]
                .iter()
                .any(|s| name.to_ascii_lowercase().starts_with(s))
                    || Path::new(dir)
                        .components()
                        .any(|c| !matches!(c, std::path::Component::Normal(_)))
                {
                    continue;
                }
                let install_dir = apps.join("common").join(dir);
                if !install_dir.is_dir() {
                    continue;
                }
                let mut executables = vec![];
                if only.is_none() {
                    candidates(&install_dir, &mut executables, 0)
                }
                executables.sort_by_key(|p| {
                    (
                        normalize(&p.file_stem().unwrap_or_default().to_string_lossy())
                            != normalize(name),
                        p.components().count(),
                        p.clone(),
                    )
                });
                let prefix = linux.then(|| {
                    let rel = format!("steamapps/compatdata/{id}/pfx");
                    libs.iter()
                        .map(|l| l.join(&rel))
                        .find(|p| p.is_dir())
                        .unwrap_or_else(|| lib.join(rel))
                });
                let proton = prefix.as_ref().and_then(|p| {
                    choose(&tools, config.find("compattoolmapping"), &id.to_string(), p)
                });
                games.insert(
                    id,
                    Game {
                        app_id: id,
                        name: name.into(),
                        install_dir,
                        executables,
                        prefix_exists: prefix.as_ref().is_some_and(|p| p.is_dir()),
                        prefix,
                        proton,
                        steam_root: root.clone(),
                    },
                );
            }
        }
    }
    let mut out: Vec<_> = games.into_values().collect();
    out.sort_by_key(|g| g.name.to_lowercase());
    out
}

#[test]
fn secondary_library_and_mapping() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let lib = root.join("secondary");
    for d in [
        "steamapps/common/Proton 9.0",
        "config",
        "secondary/steamapps/common/My VN",
        "secondary/steamapps/common/Proton Experimental",
        "secondary/steamapps/compatdata/44/pfx",
    ] {
        fs::create_dir_all(root.join(d)).unwrap()
    }
    fs::write(
        root.join("steamapps/libraryfolders.vdf"),
        format!(
            r#""libraryfolders" {{ "1" {{ "path" {:?} "apps" {{ "44" "0" }} }} }}"#,
            lib
        ),
    )
    .unwrap();
    fs::write(root.join("config/config.vdf"),r#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { "0" { "name" "proton_experimental" } "44" { "compat_tool" "proton_90" } } } } } }"#).unwrap();
    for (id, name) in [(44, "My VN"), (55, "Proton Experimental")] {
        fs::write(
            lib.join(format!("steamapps/appmanifest_{id}.acf")),
            format!(r#""AppState" {{ "appid" "{id}" "name" "{name}" "installdir" "{name}" }}"#),
        )
        .unwrap();
    }
    for f in [
        "steamapps/common/Proton 9.0/proton",
        "secondary/steamapps/common/Proton Experimental/proton",
        "secondary/steamapps/common/My VN/game.exe",
    ] {
        fs::write(root.join(f), "").unwrap()
    }
    let g = scan(vec![root.into()], true, None);
    assert_eq!(g.len(), 1);
    assert!(g[0].prefix_exists);
    assert_eq!(g[0].executables.len(), 1);
    assert!(g[0].proton.as_ref().unwrap().ends_with("Proton 9.0/proton"));
}

#[test]
#[ignore = "optional smoke test with the local Steam libraries"]
fn local_scan() {
    let runtime = crate::platform::current();
    let games = scan(
        runtime.steam_roots(),
        runtime.info().uses_compat_layer,
        None,
    );
    println!(
        "Games {}, with Windows candidates {}, with prefix {}, with Proton {}",
        games.len(),
        games.iter().filter(|g| !g.executables.is_empty()).count(),
        games.iter().filter(|g| g.prefix_exists).count(),
        games.iter().filter(|g| g.proton.is_some()).count()
    );
    for game in games {
        assert!(game.install_dir.is_dir());
        assert!(game
            .executables
            .iter()
            .all(|p| p.starts_with(&game.install_dir)));
    }
}

#[test]
fn global_proton_and_version_fallback() {
    let tmp = tempfile::tempdir().unwrap();
    let pfx = tmp.path().join("pfx");
    let a = tmp.path().join("Proton 9.0");
    let b = tmp.path().join("Proton - Experimental");
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&b).unwrap();
    fs::write(a.join("version"), "9.0-1").unwrap();
    fs::write(tmp.path().join("version"), "9.0-1").unwrap();
    let tools = [a.join("proton"), b.join("proton")];
    let config = tmp.path().join("config.vdf");
    fs::write(
        &config,
        r#""CompatToolMapping" { "0" { "name" "proton_experimental" } }"#,
    )
    .unwrap();
    let mapping = Node::read(config);
    assert_eq!(
        choose(&tools, mapping.find("compattoolmapping"), "42", &pfx),
        Some(b.join("proton"))
    );
    assert_eq!(choose(&tools, None, "42", &pfx), Some(a.join("proton")));
}

#[test]
fn prefix_identifies_experimental_even_when_versions_overlap() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let tools = [
        root.join("Proton 11.0/proton"),
        root.join("Proton - Experimental/proton"),
    ];
    fs::write(root.join("version"), "11.0-100").unwrap();
    fs::write(
        root.join("config_info"),
        format!(
            "11.0-100\n{}/files/lib/\n",
            tools[1].parent().unwrap().display()
        ),
    )
    .unwrap();
    assert_eq!(
        choose(&tools, None, "2873080", &root.join("pfx")),
        Some(tools[1].clone())
    );
}
