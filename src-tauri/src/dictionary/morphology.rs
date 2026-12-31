//! Asakura (`asakura-seg`) uses Sudachi.rs for Japanese segmentation.
//! Sudachi identifies lexical boundaries. Keep the dictionary mapped and cache
//! only linguistic data, never ranks or mutable vocabulary state.
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs,
    io::{self, Cursor},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};
use sudachi::{
    analysis::{stateless_tokenizer::StatelessTokenizer, Mode, Tokenize},
    config::Config,
    dic::dictionary::JapaneseDictionary,
};

const SHA: &str = "e815659f6ad6f6118725103d47d317d660276ff3a15f668f8fc123ec3c4e6646";
type Error = Box<dyn std::error::Error + Send + Sync>;
static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();
static DICT: OnceLock<Option<JapaneseDictionary>> = OnceLock::new();

fn valid(path: &Path) -> io::Result<bool> {
    let mut sha = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut sha)?;
    Ok(format!("{:x}", sha.finalize()) == SHA)
}

fn load(dir: &Path) -> Result<JapaneseDictionary, Error> {
    let file = dir.join("core-20261015.dic");
    if !valid(&file).unwrap_or(false) {
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        let mut zip = zip::ZipArchive::new(Cursor::new(
            include_bytes!("../../resources/sudachi/core.zip").as_slice(),
        ))?;
        io::copy(&mut zip.by_name("system.dic")?, &mut tmp)?;
        if !valid(tmp.path())? {
            return Err("Sudachi dictionary checksum mismatch".into());
        }
        tmp.persist(&file)?;
    }
    let cfg = Config::new_embedded()?.with_system_dic(file);
    Ok(JapaneseDictionary::from_cfg(&cfg)?)
}

fn dictionary() -> Option<&'static JapaneseDictionary> {
    DICT.get_or_init(|| {
        let result = if let Some(dir) = DIRECTORY.get() {
            load(dir)
        } else {
            // Standalone tests and library callers don't have a Tauri profile.
            let dir = tempfile::tempdir().ok()?;
            load(dir.path())
        };
        result
            .map_err(|e| tracing::warn!(%e,"Sudachi unavailable, using rule-based lookup"))
            .ok()
    })
    .as_ref()
}

pub fn prepare(dir: PathBuf) {
    let _ = DIRECTORY.set(dir);
    tauri::async_runtime::spawn_blocking(dictionary);
}

#[derive(Debug, Clone)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub lemma: String,
    pub reading: String,
    pub pos: String,
    pub proper: bool,
    pub parts: Vec<String>,
}

pub(crate) fn tokenize(text: &str) -> Option<Vec<Span>> {
    let tokenizer = StatelessTokenizer::new(dictionary()?);
    let tokens = tokenizer.tokenize(text, Mode::C, false).ok()?;
    let mut spans: Vec<Span> = Vec::new();
    for token in tokens.iter() {
        let start = token.begin_c();
        let end = token.end_c();
        if end <= start {
            continue;
        }
        let tags = token.part_of_speech();
        let pos = tags.first()?.as_str();
        let surface = token.surface().to_string();
        if let Some(prev) = spans.last_mut().filter(|s| s.end == start) {
            let last = prev.parts.last()?.as_str();
            let join = match prev.pos.as_str() {
                "動詞" | "形容詞" => {
                    pos == "助動詞"
                        || (matches!(surface.as_str(), "て" | "で" | "ば" | "ちゃ" | "きゃ")
                            && tags.get(1).is_some_and(|s| s == "接続助詞"))
                        || (matches!(last, "て" | "で")
                            && matches!(token.dictionary_form(), "いる" | "しまう" | "おく"))
                        || (pos == "形容詞"
                            && token.dictionary_form() == "ない"
                            && prev.pos == "形容詞")
                }
                "名詞" | "形状詞" => {
                    surface == "じゃ" || (last == "じゃ" && token.dictionary_form() == "ない")
                }
                _ => false,
            };
            if join {
                prev.end = end;
                prev.parts.push(surface);
                continue;
            }
        }
        spans.push(Span {
            start,
            end,
            lemma: token.dictionary_form().into(),
            reading: super::hiragana(token.reading_form()),
            pos: pos.into(),
            proper: tags.get(1).is_some_and(|s| s == "固有名詞"),
            parts: vec![surface],
        });
    }
    Some(spans)
}

type Cache = VecDeque<(String, Arc<Vec<Span>>)>;
static CACHE: Mutex<Cache> = Mutex::new(VecDeque::new());
pub async fn analyze(text: &str) -> Option<Arc<Vec<Span>>> {
    if text.len() > 8192 {
        return None;
    }
    if let Some((_, spans)) = CACHE.lock().ok()?.iter().find(|(key, _)| key == text) {
        return Some(spans.clone());
    }
    let owned = text.to_owned();
    tokio::task::spawn_blocking(move || {
        let spans = Arc::new(tokenize(&owned)?);
        let mut cache = CACHE.lock().ok()?;
        cache.truncate(31);
        cache.push_front((owned, spans.clone()));
        Some(spans)
    })
    .await
    .ok()
    .flatten()
}

#[tokio::test]
async fn analyzes_japanese_in_original_coordinates() {
    let text = "🌸リリスよ。もう忘れたの？";
    let spans = analyze(text).await.unwrap();
    assert!(Arc::ptr_eq(&spans, &analyze(text).await.unwrap()));
    assert!(spans
        .iter()
        .any(|s| s.proper && s.lemma == "リリス" && s.start == 1 && s.reading == "りりす"));
    let verb = spans.iter().find(|s| s.lemma == "忘れる").unwrap();
    assert_eq!(verb.parts, ["忘れ", "た"]);
    assert_eq!(
        spans.iter().find(|s| s.start == verb.end).unwrap().pos,
        "助詞"
    );
    for s in [
        "食べさせられなかった",
        "行っちゃった",
        "読んでいる",
        "見とく",
        "行かなくちゃ",
        "走っています",
        "美味しくなかった",
    ] {
        let spans = analyze(s).await.unwrap();
        assert_eq!(spans.len(), 1, "{spans:?}");
    }
}

/// Prefer a cheaper Sudachi path only when it repairs a broken lexical unit.
/// Called from the blocking OCR worker, never from the pointer polling loop.
pub(crate) fn ocr_cost(text: &str, at: usize) -> Option<(i32, usize)> {
    // Desktop initialization hashes the dictionary on another thread.
    // Do not block the first OCR frame while that verification is pending.
    if DIRECTORY.get().is_some() && DICT.get().is_none() {
        return None;
    }
    let tokenizer = StatelessTokenizer::new(dictionary()?);
    let tokens = tokenizer.tokenize(text, Mode::C, false).ok()?;
    let token = tokens
        .iter()
        .find(|t| (t.begin_c()..t.end_c()).contains(&at))?;
    if token.part_of_speech().get(1)?.as_str() == "固有名詞" {
        return None;
    }
    let len = if token.is_oov() {
        0
    } else {
        token.end_c() - token.begin_c()
    };
    Some((tokens.iter().last()?.total_cost(), len))
}
