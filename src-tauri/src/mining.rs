use crate::{
    dictionary::{hiragana, invalid, lookup::DictionaryMatch},
    error::AppResult,
    integrations::anki::Anki,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::SqlitePool;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Fields {
    pub word: String,
    pub reading: String,
    pub sentence: String,
    pub meaning: String,
    pub frequency: String,
    pub picture: String,
    pub audio: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub deck: String,
    pub model: String,
    pub fields: Fields,
    pub tags: Vec<String>,
    pub allow_duplicates: bool,
    pub highlight: bool,
    pub image: bool,
    pub image_max_width: u32,
    pub image_quality: u8,
    pub audio: bool,
    pub audio_buffer_secs: u32,
    pub channels: u16,
    pub pre_pad_ms: u32,
    pub post_pad_ms: u32,
    pub max_duration_ms: u32,
    pub monitor: bool,
    pub fallback: bool,
    pub window_title: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            deck: String::new(),
            model: String::new(),
            fields: Fields::default(),
            tags: vec!["kotozumi".into()],
            allow_duplicates: false,
            highlight: true,
            image: false,
            image_max_width: 1280,
            image_quality: 80,
            audio: false,
            audio_buffer_secs: 30,
            channels: 1,
            pre_pad_ms: 300,
            post_pad_ms: 200,
            max_duration_ms: 15000,
            monitor: false,
            fallback: false,
            window_title: String::new(),
        }
    }
}
impl Settings {
    pub fn validate(&self) -> AppResult<()> {
        if !(160..=4096).contains(&self.image_max_width)
            || !(1..=100).contains(&self.image_quality)
            || !(1..=120).contains(&self.audio_buffer_secs)
            || !(1..=2).contains(&self.channels)
            || self.pre_pad_ms > 5000
            || self.post_pad_ms > 5000
            || !(100..=120000).contains(&self.max_duration_ms)
        {
            return Err(invalid("Parámetros de captura fuera de rango"));
        }
        let f = &self.fields;
        let mut seen = std::collections::HashSet::new();
        for name in [
            &f.word,
            &f.reading,
            &f.sentence,
            &f.meaning,
            &f.frequency,
            &f.picture,
            &f.audio,
        ] {
            if !name.is_empty() && !seen.insert(name) {
                return Err(invalid(format!("Campo asignado dos veces: {name}")));
            }
        }
        Ok(())
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    #[serde(default)]
    pub text_only: bool,
    pub line_id: i64,
    pub text: String,
    pub captured_at: DateTime<Utc>,
    pub offset: usize,
    pub entry: DictionaryMatch,
}
#[derive(Default)]
pub struct Media {
    pub image: Option<Vec<u8>>,
    pub audio: Option<(Vec<u8>, &'static str)>,
    pub warnings: Vec<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MineResult {
    pub note_id: i64,
    pub attached_image: bool,
    pub attached_audio: bool,
    pub warnings: Vec<String>,
    pub known_state: String,
}
fn html(s: &str) -> String {
    html_escape::encode_text(s).replace('\n', "<br>")
}
fn sentence(r: &Request, highlight: bool) -> String {
    let before: String = r.text.chars().take(r.offset).collect();
    if !highlight || !r.text[before.len()..].starts_with(&r.entry.matched_text) {
        return html(&r.text);
    }
    format!(
        "{}<b>{}</b>{}",
        html(&before),
        html(&r.entry.matched_text),
        html(&r.text[before.len() + r.entry.matched_text.len()..])
    )
}
async fn upload(
    anki: &Anki,
    name: &str,
    data: &[u8],
    warnings: &mut Vec<String>,
) -> Option<String> {
    match tokio::time::timeout(
        std::time::Duration::from_secs(5),
        anki.store_media_file(name, data),
    )
    .await
    {
        Ok(Ok(s)) if !s.is_empty() && !s.contains(['<', '>', '"', ']', '/', '\\']) => Some(s),
        Ok(Err(e)) => {
            warnings.push(format!("{name}: {e}"));
            None
        }
        _ => {
            warnings.push(format!("No se confirmó la subida de {name}"));
            None
        }
    }
}
pub async fn submit(
    anki: &Anki,
    pool: &SqlitePool,
    s: &Settings,
    r: &Request,
    vn_id: i64,
    title: &str,
    mut media: Media,
) -> AppResult<MineResult> {
    let e = &r.entry;
    let f = &s.fields;
    if s.deck.trim().is_empty() || s.model.trim().is_empty() {
        return Err(invalid(
            "Configura el mazo y el tipo de nota en Ajustes → Minado",
        ));
    }
    if !s.allow_duplicates
        && !f.word.is_empty()
        && anki
            .check_duplicate(&s.deck, &f.word, &e.expression)
            .await?
    {
        return Err(invalid(
            "Ya en Anki. Activa Permitir duplicados en Ajustes para volver a minar.",
        ));
    }
    let mut fields = BTreeMap::new();
    let mut put = |key: &str, value: String| {
        if !key.is_empty() {
            fields.insert(key.to_string(), value);
        }
    };
    put(&f.word, html(&e.expression));
    put(
        &f.reading,
        html(if e.reading.is_empty() {
            &e.expression
        } else {
            &e.reading
        }),
    );
    put(&f.sentence, sentence(r, s.highlight));
    put(
        &f.meaning,
        e.glosses
            .iter()
            .map(|g| html(g))
            .collect::<Vec<_>>()
            .join("<br>"),
    );
    let ranks = [("VN", e.jiten_vn_rank), ("Global", e.jiten_global_rank)]
        .into_iter()
        .filter_map(|(k, v)| v.map(|v| format!("{k} #{v}")))
        .collect::<Vec<_>>();
    put(&f.frequency, ranks.join(" · "));
    if fields.is_empty() {
        return Err(invalid("Asigna al menos un campo de texto en Ajustes"));
    }
    let prefix = format!("kotozumi_{vn_id}_{}", r.captured_at.timestamp_micros());
    let mut attached_image = false;
    let mut attached_audio = false;
    if let Some(data) = media.image {
        if let Some(name) = upload(anki, &format!("{prefix}.jpg"), &data, &mut media.warnings).await
        {
            fields.insert(f.picture.clone(), format!(r#"<img src="{name}">"#));
            attached_image = true;
        }
    }
    if let Some((data, ext)) = media.audio {
        if let Some(name) =
            upload(anki, &format!("{prefix}.{ext}"), &data, &mut media.warnings).await
        {
            fields.insert(f.audio.clone(), format!("[sound:{name}]"));
            attached_audio = true;
        }
    }
    let slug = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase();
    let mut tags = s.tags.clone();
    if !slug.is_empty() {
        tags.push(slug)
    }
    let note_id = anki
        .add_note(
            json!({"deckName":s.deck,"modelName":s.model,"fields":fields,"tags":tags,
        "options":{"allowDuplicate":s.allow_duplicates,"duplicateScope":"deck"}}),
        )
        .await?;
    // A completed addNote must never look like a failed request if local storage is busy.
    let reading = hiragana(&e.reading);
    let key = if reading == hiragana(&e.expression) {
        ""
    } else {
        &reading
    };
    let now = Utc::now().to_rfc3339();
    let known_state=match tokio::time::timeout(std::time::Duration::from_secs(3),sqlx::query_scalar::<_,String>(
        "INSERT INTO known_words(lemma,reading,state,source,updated_at,deleted_at) VALUES(?,?,'young','anki',?,NULL)
         ON CONFLICT(lemma,reading) DO UPDATE SET
         state=CASE WHEN state='new' OR deleted_at IS NOT NULL THEN 'young' ELSE state END,
         source=CASE WHEN state IN ('new','young') OR deleted_at IS NOT NULL THEN 'anki' ELSE source END,
         updated_at=excluded.updated_at,
         deleted_at=NULL RETURNING state")
        .bind(&e.expression).bind(key).bind(&now).fetch_one(pool)).await{
        Ok(Ok(state))=>state,
        _=>{media.warnings.push("Nota creada. Sincroniza Anki para actualizar el vocabulario local.".into());"young".into()}
    };
    Ok(MineResult {
        note_id,
        attached_image,
        attached_audio,
        warnings: media.warnings,
        known_state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connect_in_memory;
    use wiremock::{
        matchers::{body_partial_json, method},
        Mock, MockServer, ResponseTemplate,
    };
    async fn expect(
        server: &MockServer,
        action: &str,
        params: serde_json::Value,
        result: serde_json::Value,
        error: Option<&str>,
    ) {
        Mock::given(method("POST"))
            .and(body_partial_json(
                json!({"action":action,"version":6,"params":params}),
            ))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({"result":result,"error":error})),
            )
            .expect(1)
            .mount(server)
            .await;
    }
    fn request() -> Request {
        serde_json::from_value(json!({"lineId":1,"text":"猫と猫<","capturedAt":"1970-01-01T00:00:01Z","offset":2,
            "entry":{"expression":"猫","reading":"ねこ","matchedText":"猫","matchLen":1,"glosses":["cat & kitten"],"posTags":["n"],"knownState":"new","jitenVnRank":2}})).unwrap()
    }
    fn config() -> Settings {
        Settings {
            deck: "VN".into(),
            model: "Basic".into(),
            fields: Fields {
                word: "Word".into(),
                sentence: "Line".into(),
                meaning: "Meaning".into(),
                picture: "Image".into(),
                audio: "Sound".into(),
                ..Default::default()
            },
            image: true,
            audio: true,
            ..Default::default()
        }
    }
    #[tokio::test]
    async fn adds_media_text_and_updates_vocabulary() {
        for mode in 0..3 {
            let db = connect_in_memory().await.unwrap();
            let server = MockServer::start().await;
            let anki = Anki::new(&server.uri()).unwrap();
            let mut media = Media::default();
            expect(
                &server,
                "findNotes",
                json!({"query":"\"deck:VN\" \"Word:猫\""}),
                json!([]),
                None,
            )
            .await;
            let mut fields =
                json!({"Word":"猫","Line":"猫と<b>猫</b>&lt;","Meaning":"cat &amp; kitten"});
            if mode != 0 {
                media.image = Some(vec![1, 2, 3]);
                media.audio = Some((vec![4, 5, 6], "ogg"));
                let image = "kotozumi_7_1000000.jpg";
                let audio = "kotozumi_7_1000000.ogg";
                expect(
                    &server,
                    "storeMediaFile",
                    json!({"filename":image,"data":"AQID"}),
                    json!(image),
                    (mode == 1).then_some("disk full"),
                )
                .await;
                expect(
                    &server,
                    "storeMediaFile",
                    json!({"filename":audio,"data":"BAUG"}),
                    json!(audio),
                    None,
                )
                .await;
                if mode == 2 {
                    fields["Image"] = json!(format!(r#"<img src="{image}">"#))
                }
                fields["Sound"] = json!(format!("[sound:{audio}]"));
            }
            expect(&server,"addNote",json!({"note":{"deckName":"VN","modelName":"Basic","fields":fields,"tags":["kotozumi","my-novel"]}}),json!(123),None).await;
            let result = submit(&anki, &db, &config(), &request(), 7, "My Novel", media)
                .await
                .unwrap();
            assert_eq!(result.note_id, 123);
            assert_eq!(result.attached_image, mode == 2);
            assert_eq!(result.attached_audio, mode != 0);
            assert_eq!(!result.warnings.is_empty(), mode == 1);
            let word: (String, String) = sqlx::query_as(
                "SELECT state,source FROM known_words WHERE lemma='猫' AND reading='ねこ'",
            )
            .fetch_one(&db)
            .await
            .unwrap();
            assert_eq!(word, ("young".into(), "anki".into()));
            let requests = server.received_requests().await.unwrap();
            assert_eq!(
                requests
                    .last()
                    .unwrap()
                    .body_json::<serde_json::Value>()
                    .unwrap()["params"]["note"]["fields"],
                fields
            );
        }
    }
    #[tokio::test]
    async fn duplicate_prevents_upload_and_failed_add_does_not_mark_word() {
        let db = connect_in_memory().await.unwrap();
        let server = MockServer::start().await;
        let anki = Anki::new(&server.uri()).unwrap();
        expect(&server, "findNotes", json!({}), json!([1]), None).await;
        let mut s = config();
        assert!(
            submit(&anki, &db, &s, &request(), 7, "VN", Media::default())
                .await
                .is_err()
        );
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
        s.allow_duplicates = true;
        expect(
            &server,
            "addNote",
            json!({"note":{"options":{"allowDuplicate":true}}}),
            json!(null),
            Some("missing deck"),
        )
        .await;
        assert!(
            submit(&anki, &db, &s, &request(), 7, "VN", Media::default())
                .await
                .is_err()
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM known_words")
                .fetch_one(&db)
                .await
                .unwrap(),
            0
        );
    }
}
