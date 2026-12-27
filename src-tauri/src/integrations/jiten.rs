//! HTTP client for `api.jiten.moe`.
//!
//! Verified against the live API / OpenAPI schema (2026-12):
//! * `GET /api/media-deck/get-media-decks?titleFilter=&mediaType=7` →
//!   `{ data: DeckDto[], totalItems, pageSize, currentOffset }`
//! * `GET /api/media-deck/{id}/detail` → `{ data: { mainDeck: DeckDto, … } }`;
//!   unknown ids answer **HTTP 200** with `{"data":null}` or an empty body.
//! * `GET /api/media-deck/by-link-id/2/{vndbId}` → `number[]` (needs the `v` prefix).
//! * `GET /api/api-key/info` → 401 for invalid keys.
//! * Auth: `X-Api-Key: ak_…` (never `Bearer`).

use std::time::Duration;

use reqwest::header::CONTENT_TYPE;
use reqwest::StatusCode;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

pub const DEFAULT_BASE_URL: &str = "https://api.jiten.moe";
pub const MEDIA_TYPE_VISUAL_NOVEL: i32 = 7;
pub const LINK_TYPE_VNDB: i32 = 2;
const API_KEY_HEADER: &str = "X-Api-Key";
const SEARCH_LIMIT: u32 = 24;

#[derive(Debug, thiserror::Error)]
pub enum JitenError {
    #[error("Jiten no encontró el recurso solicitado")]
    NotFound,
    #[error("La API key de Jiten es inválida o fue revocada")]
    Unauthorized,
    #[error("Límite de peticiones o cuota diaria de Jiten agotada; inténtalo más tarde")]
    RateLimited,
    #[error("Jiten respondió HTTP {status}: {message}")]
    Http { status: u16, message: String },
    #[error("Error de red al contactar con Jiten: {0}")]
    Network(String),
    #[error("Respuesta inesperada de Jiten: {0}")]
    Decode(String),
}

impl JitenError {
    pub fn kind(&self) -> &'static str {
        match self {
            JitenError::NotFound => "jitenNotFound",
            JitenError::Unauthorized => "jitenUnauthorized",
            JitenError::RateLimited => "jitenRateLimited",
            JitenError::Http { .. } => "jitenHttp",
            JitenError::Network(_) => "jitenNetwork",
            JitenError::Decode(_) => "jitenDecode",
        }
    }
}

impl From<reqwest::Error> for JitenError {
    fn from(err: reqwest::Error) -> Self {
        JitenError::Network(err.to_string())
    }
}

// ---------------------------------------------------------------------------
// Wire DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct Paginated<T> {
    data: T,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeckDetail {
    main_deck: Option<JitenDeck>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JitenLink {
    #[serde(default)]
    pub link_type: i32,
    #[serde(default)]
    pub url: String,
}

/// Subset of Jiten's `DeckDto` used by Kotozumi.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JitenDeck {
    pub deck_id: i64,
    #[serde(default)]
    pub original_title: Option<String>,
    #[serde(default)]
    pub romaji_title: Option<String>,
    #[serde(default)]
    pub english_title: Option<String>,
    #[serde(default)]
    pub cover_name: Option<String>,
    #[serde(default)]
    pub release_date: Option<String>,
    #[serde(default)]
    pub media_type: Option<i32>,
    #[serde(default)]
    pub character_count: Option<i64>,
    #[serde(default)]
    pub difficulty: Option<i32>,
    #[serde(default)]
    pub difficulty_raw: Option<f64>,
    #[serde(default)]
    pub coverage: Option<f64>,
    #[serde(default)]
    pub unique_coverage: Option<f64>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub links: Vec<JitenLink>,
}

fn null_as_default<'de, D, T>(de: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(de)?.unwrap_or_default())
}

impl JitenDeck {
    pub fn display_title(&self) -> String {
        [
            &self.original_title,
            &self.romaji_title,
            &self.english_title,
        ]
        .into_iter()
        .flatten()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .unwrap_or("Sin título")
        .to_owned()
    }

    pub fn vndb_id(&self) -> Option<String> {
        self.links
            .iter()
            .filter(|l| l.link_type == LINK_TYPE_VNDB)
            .find_map(|l| normalize_vndb_id(&l.url))
    }

    /// Difficulty on Jiten's 0–5 scale; negative values mean "not computed".
    pub fn difficulty_score(&self) -> Option<f64> {
        self.difficulty_raw
            .filter(|d| *d >= 0.0)
            .or_else(|| self.difficulty.filter(|d| *d >= 0).map(f64::from))
    }

    pub fn cover_url(&self) -> Option<&str> {
        self.cover_name
            .as_deref()
            .map(str::trim)
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
    }

    /// Coverage is only meaningful for authenticated requests (anonymous → 0).
    pub fn preview(&self, authenticated: bool) -> JitenDeckPreview {
        JitenDeckPreview {
            deck_id: self.deck_id,
            title: self.display_title(),
            original_title: self.original_title.clone(),
            romaji_title: self.romaji_title.clone(),
            english_title: self.english_title.clone(),
            cover_url: self.cover_url().map(str::to_owned),
            difficulty: self.difficulty_score(),
            character_count: self.character_count,
            coverage: self.coverage.filter(|_| authenticated),
            unique_coverage: self.unique_coverage.filter(|_| authenticated),
            vndb_id: self.vndb_id(),
            release_year: self
                .release_date
                .as_deref()
                .and_then(|d| d.get(..4))
                .and_then(|y| y.parse().ok())
                .filter(|y: &i32| *y > 1900),
        }
    }
}

/// Frontend-facing preview of a Jiten deck (search results / modal preview).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JitenDeckPreview {
    pub deck_id: i64,
    pub title: String,
    pub original_title: Option<String>,
    pub romaji_title: Option<String>,
    pub english_title: Option<String>,
    pub cover_url: Option<String>,
    pub difficulty: Option<f64>,
    pub character_count: Option<i64>,
    pub coverage: Option<f64>,
    pub unique_coverage: Option<f64>,
    pub vndb_id: Option<String>,
    pub release_year: Option<i32>,
}

/// Extracts a canonical VNDB id (`v1234`) from `v1234`, `V1234` or a vndb.org URL.
pub fn normalize_vndb_id(input: &str) -> Option<String> {
    let s = input.trim();
    let tail = match s.to_ascii_lowercase().find("vndb.org/") {
        Some(pos) => s[pos + "vndb.org/".len()..]
            .split(['/', '?', '#'])
            .next()
            .unwrap_or(""),
        None => s,
    };
    let digits = tail.strip_prefix(['v', 'V'])?;
    (!digits.is_empty() && digits.len() <= 9 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("v{}", digits.trim_start_matches('0').max("0")))
}

/// Defensive decoding: maps auth / quota status codes and treats empty 200 bodies as "not found".
fn decode<T: DeserializeOwned>(status: StatusCode, body: &str) -> Result<T, JitenError> {
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(JitenError::Unauthorized),
        StatusCode::NOT_FOUND => return Err(JitenError::NotFound),
        StatusCode::TOO_MANY_REQUESTS => return Err(JitenError::RateLimited),
        s if !s.is_success() => {
            return Err(JitenError::Http {
                status: s.as_u16(),
                message: body.trim().chars().take(200).collect(),
            })
        }
        _ => {}
    }
    if body.trim().is_empty() {
        return Err(JitenError::NotFound);
    }
    serde_json::from_str(body).map_err(|e| JitenError::Decode(e.to_string()))
}

// ---------------------------------------------------------------------------
// Client
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct JitenClient {
    http: reqwest::Client,
    base_url: String,
}

/// A downloaded image and its MIME type, if the server declared one.
pub struct DownloadedImage {
    pub bytes: Vec<u8>,
    pub content_type: Option<String>,
}

impl JitenClient {
    pub async fn frequency_csv(&self, vn: bool) -> Result<Vec<u8>, JitenError> {
        let mut req = self
            .http
            .get(format!("{}/api/frequency-list/download", self.base_url))
            .query(&[("downloadType", "csv")]);
        if vn {
            req = req.query(&[("mediaType", MEDIA_TYPE_VISUAL_NOVEL)]);
        }
        let response = req.timeout(Duration::from_secs(120)).send().await?;
        if !response.status().is_success() {
            return decode(response.status(), "Frecuencias no disponibles");
        }
        Ok(response.bytes().await?.to_vec())
    }

    // exportKanaOnly=true includes kana forms alongside kanji. This export
    // supplies surface forms only, without a separate phonetic reading.
    pub async fn vocabulary(
        &self,
        key: &str,
    ) -> Result<Vec<crate::dictionary::vocabulary::Word>, JitenError> {
        use crate::dictionary::vocabulary::{Level, Word};
        let res = self
            .http
            .get(format!(
                "{}/api/user/vocabulary/export-words",
                self.base_url
            ))
            .query(&[("exportKanaOnly", true)])
            .header(API_KEY_HEADER, key)
            .send()
            .await?;
        let status = res.status();
        if status == StatusCode::NO_CONTENT {
            return Ok(vec![]);
        }
        let body = res.text().await?;
        if !status.is_success() || body.trim().is_empty() {
            return decode::<()>(status, &body).map(|_| vec![]);
        }
        let mut words = vec![];
        let mut level = None;
        for line in body
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            level = Some(match line {
                "=== MASTERED ===" => Level::Mastered,
                "=== MATURE ===" => Level::Mature,
                "=== YOUNG ===" => Level::Young,
                "=== BLACKLISTED ===" => Level::Blacklisted,
                _ => {
                    if line.starts_with("===") || level.is_none() {
                        return Err(JitenError::Decode(
                            "Formato de vocabulario desconocido".into(),
                        ));
                    }
                    words.push(Word(line.to_owned(), String::new(), level.clone().unwrap()));
                    continue;
                }
            });
        }
        Ok(words)
    }
    pub fn new(base_url: impl Into<String>) -> Result<Self, JitenError> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("Kotozumi/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self {
            http,
            base_url: base_url.into().trim_end_matches('/').to_owned(),
        })
    }

    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
        api_key: Option<&str>,
    ) -> Result<T, JitenError> {
        let mut req = self
            .http
            .get(format!("{}{}", self.base_url, path))
            .query(query);
        if let Some(key) = api_key {
            req = req.header(API_KEY_HEADER, key);
        }
        let res = req.send().await?;
        let status = res.status();
        let body = res.text().await?;
        decode(status, &body)
    }

    pub async fn search_visual_novels(
        &self,
        title: &str,
        api_key: Option<&str>,
    ) -> Result<Vec<JitenDeck>, JitenError> {
        let query = [
            ("titleFilter", title.trim().to_owned()),
            ("mediaType", MEDIA_TYPE_VISUAL_NOVEL.to_string()),
            ("limit", SEARCH_LIMIT.to_string()),
        ];
        let page: Paginated<Option<Vec<JitenDeck>>> = self
            .get("/api/media-deck/get-media-decks", &query, api_key)
            .await?;
        Ok(page.data.unwrap_or_default())
    }

    pub async fn deck_ids_by_vndb(
        &self,
        vndb_id: &str,
        api_key: Option<&str>,
    ) -> Result<Vec<i64>, JitenError> {
        let id = normalize_vndb_id(vndb_id).ok_or(JitenError::NotFound)?;
        let ids: Option<Vec<i64>> = self
            .get(
                &format!("/api/media-deck/by-link-id/{LINK_TYPE_VNDB}/{id}"),
                &[],
                api_key,
            )
            .await?;
        Ok(ids.unwrap_or_default())
    }

    pub async fn deck_detail(
        &self,
        deck_id: i64,
        api_key: Option<&str>,
    ) -> Result<JitenDeck, JitenError> {
        let page: Paginated<Option<DeckDetail>> = self
            .get(&format!("/api/media-deck/{deck_id}/detail"), &[], api_key)
            .await?;
        page.data
            .and_then(|d| d.main_deck)
            .ok_or(JitenError::NotFound)
    }

    /// Validates a key against an authenticated endpoint.
    pub async fn verify_api_key(&self, api_key: &str) -> Result<(), JitenError> {
        let res = self
            .http
            .get(format!("{}/api/api-key/info", self.base_url))
            .header(API_KEY_HEADER, api_key)
            .send()
            .await?;
        match res.status() {
            s if s.is_success() => Ok(()),
            s => decode::<serde_json::Value>(s, &res.text().await.unwrap_or_default()).map(|_| ()),
        }
    }

    pub async fn download_image(&self, url: &str) -> Result<DownloadedImage, JitenError> {
        let res = self.http.get(url).send().await?;
        let status = res.status();
        if !status.is_success() {
            return Err(if status == StatusCode::NOT_FOUND {
                JitenError::NotFound
            } else {
                JitenError::Http {
                    status: status.as_u16(),
                    message: "cover download failed".into(),
                }
            });
        }
        let content_type = res
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let bytes = res.bytes().await?.to_vec();
        if bytes.is_empty() {
            return Err(JitenError::NotFound);
        }
        Ok(DownloadedImage {
            bytes,
            content_type,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const SEARCH_BODY: &str = r#"{"data":[{"deckId":283,"creationDate":"2025-03-25T13:27:33+00:00",
        "releaseDate":"2009-10-15T00:00:00","coverName":"https://cdn.jiten.moe/283/cover.jpg",
        "mediaType":7,"originalTitle":"STEINS;GATE","romajiTitle":"Steins;Gate","englishTitle":null,
        "characterCount":1234567,"difficulty":3,"difficultyRaw":3.12,"difficultyOverride":-1,
        "coverage":87.5,"uniqueCoverage":61.2,"aliases":null,
        "links":[{"linkId":186,"linkType":2,"url":"https://vndb.org/v2002","deckId":283}]}],
        "totalItems":1,"pageSize":24,"currentOffset":0}"#;

    async fn client(server: &MockServer) -> JitenClient {
        JitenClient::new(server.uri()).unwrap()
    }

    #[tokio::test]
    async fn parses_valid_search_response_and_sends_api_key_header() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/media-deck/get-media-decks"))
            .and(query_param("titleFilter", "steins"))
            .and(query_param("mediaType", "7"))
            .and(header("X-Api-Key", "ak_test"))
            .respond_with(ResponseTemplate::new(200).set_body_string(SEARCH_BODY))
            .expect(1)
            .mount(&server)
            .await;

        let decks = client(&server)
            .await
            .search_visual_novels("steins", Some("ak_test"))
            .await
            .unwrap();
        assert_eq!(decks.len(), 1);
        let deck = &decks[0];
        assert_eq!(deck.deck_id, 283);
        assert_eq!(deck.display_title(), "STEINS;GATE");
        assert_eq!(deck.vndb_id().as_deref(), Some("v2002"));
        assert_eq!(deck.difficulty_score(), Some(3.12));
        assert_eq!(
            deck.cover_url(),
            Some("https://cdn.jiten.moe/283/cover.jpg")
        );

        let preview = deck.preview(true);
        assert_eq!(preview.coverage, Some(87.5));
        assert_eq!(preview.release_year, Some(2009));
        assert_eq!(deck.preview(false).coverage, None);
    }

    #[tokio::test]
    async fn parses_detail_main_deck() {
        let server = MockServer::start().await;
        let body = r#"{"data":{"parentDeck":null,"mainDeck":{"deckId":9,"originalTitle":"ネコぱら",
            "characterCount":100,"difficultyRaw":-1,"links":[]},"subDecks":[]},"totalItems":0}"#;
        Mock::given(method("GET"))
            .and(path("/api/media-deck/9/detail"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&server)
            .await;
        let deck = client(&server).await.deck_detail(9, None).await.unwrap();
        assert_eq!(deck.deck_id, 9);
        assert_eq!(
            deck.difficulty_score(),
            None,
            "negative difficulty means not computed"
        );
    }

    #[tokio::test]
    async fn empty_200_body_is_not_found() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/media-deck/404/detail"))
            .respond_with(ResponseTemplate::new(200).set_body_string("  \n"))
            .mount(&server)
            .await;
        let err = client(&server)
            .await
            .deck_detail(404, None)
            .await
            .unwrap_err();
        assert!(matches!(err, JitenError::NotFound), "got {err:?}");
    }

    #[tokio::test]
    async fn null_data_is_not_found() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/media-deck/99999999/detail"))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(
                    r#"{"data":null,"totalItems":0,"pageSize":25,"currentOffset":0}"#,
                ),
            )
            .mount(&server)
            .await;
        let err = client(&server)
            .await
            .deck_detail(99_999_999, None)
            .await
            .unwrap_err();
        assert!(matches!(err, JitenError::NotFound), "got {err:?}");
    }

    #[tokio::test]
    async fn http_401_is_unauthorized() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/api-key/info"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/media-deck/1/detail"))
            .respond_with(ResponseTemplate::new(401).set_body_string(""))
            .mount(&server)
            .await;
        let c = client(&server).await;
        assert!(matches!(
            c.verify_api_key("ak_bad").await,
            Err(JitenError::Unauthorized)
        ));
        assert!(matches!(
            c.deck_detail(1, Some("ak_bad")).await,
            Err(JitenError::Unauthorized)
        ));
    }

    #[tokio::test]
    async fn resolves_vndb_ids_with_prefix() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/media-deck/by-link-id/2/v2002"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[283,162400]"))
            .mount(&server)
            .await;
        let ids = client(&server)
            .await
            .deck_ids_by_vndb("https://vndb.org/v2002", None)
            .await
            .unwrap();
        assert_eq!(ids, [283, 162_400]);
    }

    #[test]
    fn decode_maps_status_codes() {
        assert!(matches!(
            decode::<Vec<i64>>(StatusCode::TOO_MANY_REQUESTS, ""),
            Err(JitenError::RateLimited)
        ));
        assert!(matches!(
            decode::<Vec<i64>>(StatusCode::FORBIDDEN, ""),
            Err(JitenError::Unauthorized)
        ));
        assert!(matches!(
            decode::<Vec<i64>>(StatusCode::INTERNAL_SERVER_ERROR, "boom"),
            Err(JitenError::Http { status: 500, .. })
        ));
        assert!(matches!(
            decode::<Vec<i64>>(StatusCode::OK, "{not json"),
            Err(JitenError::Decode(_))
        ));
    }

    #[test]
    fn normalizes_vndb_ids() {
        assert_eq!(normalize_vndb_id("v2002").as_deref(), Some("v2002"));
        assert_eq!(normalize_vndb_id(" V17 ").as_deref(), Some("v17"));
        assert_eq!(
            normalize_vndb_id("https://vndb.org/v2002/chars").as_deref(),
            Some("v2002")
        );
        assert_eq!(normalize_vndb_id("2002"), None);
        assert_eq!(normalize_vndb_id("nekopara"), None);
        assert_eq!(normalize_vndb_id("v"), None);
    }
}

#[cfg(test)]
mod vocabulary_tests {
    use super::*;
    use wiremock::{
        matchers::{header, path, query_param},
        Mock, MockServer, ResponseTemplate,
    };
    #[tokio::test]
    async fn reads_state_sections_including_kana() {
        let server = MockServer::start().await;
        Mock::given(path("/api/user/vocabulary/export-words"))
            .and(header("X-Api-Key", "ak_test"))
            .and(query_param("exportKanaOnly", "true"))
            .respond_with(ResponseTemplate::new(200).set_body_string(
                "=== MASTERED ===\r\n雨\r\n=== YOUNG ===\nかな\n=== BLACKLISTED ===\n彼",
            ))
            .mount(&server)
            .await;
        let words = JitenClient::new(server.uri())
            .unwrap()
            .vocabulary("ak_test")
            .await
            .unwrap();
        assert_eq!(
            serde_json::json!(words),
            serde_json::json!([
                ["雨", "", "mastered"],
                ["かな", "", "young"],
                ["彼", "", "blacklisted"]
            ])
        );
    }
}
