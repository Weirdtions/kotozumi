//! AnkiConnect v6 vocabulary sync and note creation.
use crate::{
    dictionary::{
        invalid,
        vocabulary::{Level, Word},
    },
    error::AppResult,
};
use regex::Regex;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::LazyLock, time::Duration};

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub url: String,
    pub decks: Vec<String>,
    pub expression: String,
    pub reading: String,
    pub skip_suspended: bool,
    pub direct_hover: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            url: "http://127.0.0.1:8765".into(),
            decks: vec![],
            expression: "Expression".into(),
            reading: String::new(),
            skip_suspended: true,
            direct_hover: false,
        }
    }
}
pub struct Anki {
    http: reqwest::Client,
    url: String,
}
#[derive(Deserialize)]
struct Field {
    value: String,
}
#[derive(Deserialize)]
struct Card {
    fields: HashMap<String, Field>,
    interval: i64,
    queue: i32,
    reps: i64,
}

fn clean(text: &str) -> String {
    static MARKUP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<rt\b[^>]*>.*?</rt>|<rp\b[^>]*>.*?</rp>|<[^>]*>|\[[^\]]*\]").unwrap()
    });
    html_escape::decode_html_entities(&MARKUP.replace_all(text, ""))
        .split_whitespace()
        .collect()
}
impl Anki {
    pub async fn store_media_file(&self, filename: &str, data: &[u8]) -> AppResult<String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        self.call(
            "storeMediaFile",
            json!({"filename":filename,"data":STANDARD.encode(data)}),
        )
        .await
    }
    pub async fn check_duplicate(&self, deck: &str, field: &str, word: &str) -> AppResult<bool> {
        let escape = |v: &str| {
            v.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('*', "\\*")
                .replace('_', "\\_")
        };
        let query = format!(
            r#""deck:{}" "{}:{}""#,
            escape(deck),
            escape(field),
            escape(word)
        );
        let ids: Vec<i64> = self.call("findNotes", json!({"query":query})).await?;
        Ok(!ids.is_empty())
    }
    pub async fn add_note(&self, note: Value) -> AppResult<i64> {
        self.call("addNote", json!({"note":note})).await
    }
    pub fn new(url: &str) -> AppResult<Self> {
        let url = reqwest::Url::parse(url.trim()).map_err(invalid)?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(invalid("URL de AnkiConnect inválida"));
        }
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(invalid)?;
        Ok(Self {
            http,
            url: url.to_string(),
        })
    }
    async fn call<T: DeserializeOwned>(&self, action: &str, params: Value) -> AppResult<T> {
        let body = json!({"action":action,"version":6,"params":params});
        let reply: Value = self
            .http
            .post(&self.url)
            .json(&body)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|_| {
                invalid(
                    "No se pudo conectar con Anki. Comprueba la URL y abre Anki con AnkiConnect.",
                )
            })?
            .json()
            .await
            .map_err(invalid)?;
        if !reply["error"].is_null() {
            return Err(invalid(format!("AnkiConnect: {}", reply["error"])));
        }
        serde_json::from_value(reply["result"].clone()).map_err(invalid)
    }
    pub async fn ping(&self) -> AppResult<u32> {
        let v = self.call("version", json!({})).await?;
        if v < 6 {
            return Err(invalid("Se requiere AnkiConnect v6"));
        }
        Ok(v)
    }
    pub async fn decks(&self) -> AppResult<Vec<String>> {
        self.call("deckNames", json!({})).await
    }
    pub async fn models(&self) -> AppResult<HashMap<String, Vec<String>>> {
        let names: Vec<String> = self.call("modelNames", json!({})).await?;
        let mut fields = HashMap::new();
        for name in names {
            let values = self
                .call("modelFieldNames", json!({"modelName":name}))
                .await?;
            fields.insert(name, values);
        }
        Ok(fields)
    }
    pub async fn words(&self, p: &Preferences) -> AppResult<Vec<Word>> {
        if p.decks.is_empty() || p.expression.trim().is_empty() {
            return Err(invalid("Selecciona al menos un mazo y un campo de palabra"));
        }
        let query = p
            .decks
            .iter()
            .map(|d| format!(r#""deck:{}""#, d.replace('\\', "\\\\").replace('"', "\\\"")))
            .collect::<Vec<_>>()
            .join(" OR ");
        let ids: Vec<u64> = self.call("findCards", json!({"query":query})).await?;
        let mut words = vec![];
        for chunk in ids.chunks(500) {
            let cards: Vec<Card> = self.call("cardsInfo", json!({"cards":chunk})).await?;
            for card in cards {
                if p.skip_suspended && card.queue == -1 && card.reps == 0 {
                    continue;
                }
                let field = |name: &str| {
                    card.fields
                        .get(name.trim())
                        .map(|f| clean(&f.value))
                        .unwrap_or_default()
                };
                let lemma = field(&p.expression);
                if lemma.is_empty() {
                    continue;
                }
                let level = if card.interval >= 21 {
                    Level::Mature
                } else {
                    Level::Young
                };
                words.push(Word(lemma, field(&p.reading), level));
            }
        }
        Ok(words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{
        matchers::{body_partial_json, method},
        Mock, MockServer, ResponseTemplate,
    };
    #[tokio::test]
    async fn reads_v6_cards_without_writing() {
        let server = MockServer::start().await;
        let card = |text: &str, interval: i64, queue: i32| json!({"fields":{"Expression":{"value":text}},"interval":interval,"queue":queue,"reps":0});
        for (action, result) in [
            ("version", json!(6)),
            ("findCards", json!([1, 2, 3])),
            (
                "cardsInfo",
                json!([
                    card("<ruby>猫<rt>ねこ</rt></ruby>", 21, 2),
                    card("<b>食[た]べる</b>", 20, 1),
                    card("犬", 0, -1)
                ]),
            ),
        ] {
            Mock::given(method("POST"))
                .and(body_partial_json(json!({"action":action,"version":6})))
                .respond_with(
                    ResponseTemplate::new(200).set_body_json(json!({"result":result,"error":null})),
                )
                .expect(1)
                .mount(&server)
                .await;
        }
        let client = Anki::new(&server.uri()).unwrap();
        assert_eq!(client.ping().await.unwrap(), 6);
        let words = client
            .words(&Preferences {
                decks: vec!["VN".into()],
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(
            json!(words),
            json!([["猫", "", "mature"], ["食べる", "", "young"]])
        );
    }
    #[tokio::test]
    async fn closed_anki_is_actionable() {
        let addr = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        assert!(Anki::new(&format!("http://{addr}"))
            .unwrap()
            .ping()
            .await
            .unwrap_err()
            .to_string()
            .contains("abre Anki"));
    }
}
