//! Cadena de fuentes: API GraphQL de X (invitado) → FxTwitter (artículos) → yt-dlp → oEmbed.
//! Cada una devuelve JSON que interpreta `parser`; aquí solo hay red y procesos.

use crate::article::parse_fxtwitter_article;
use crate::error::fail_with;
use crate::parser::{self, ParseError, Post};
use serde::Serialize;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Serialize)]
pub struct Extracted {
    pub post: Post,
    /// Se guarda en la BD para saber de dónde vino.
    pub source: &'static str,
    /// true si falta algo (texto recortado, sin medios, enlaces sin expandir)
    pub partial: bool,
    /// JSON crudo de la fuente, para volver a parsearlo en el futuro (post.json)
    #[serde(skip)]
    pub raw_json: String,
}

pub(crate) const UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130 Safari/537.36";
pub(crate) const ARTICLE_SOURCE: &str = "fxtwitter-article";

pub async fn extract(id: &str) -> Result<Extracted, String> {
    let client = reqwest::Client::builder()
        .user_agent(UA)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| fail_with("internal", e))?;
    let mut tried = Vec::new();

    match graphql(&client, id).await {
        Ok(raw) => match parser::parse_syndication(&raw) {
            Ok((_, true)) => {
                return extract_article(&client, id).await
                    .and_then(|article| article.ok_or_else(|| "missing article body".to_string()))
                    .map_err(|e| fail_with("article_unavailable", e));
            }
            Ok((post, false)) => {
                let partial = post.text_truncated;
                return Ok(Extracted { post, source: "graphql", partial, raw_json: raw });
            }
            Err(e) => tried.push(format!("graphql: {}", describe(&e))),
        },
        Err(e) => tried.push(format!("graphql: {e}")),
    }

    // GraphQL puede fallar aunque FxTwitter tenga el artículo completo.
    if let Ok(Some(article)) = extract_article(&client, id).await {
        return Ok(article);
    }

    let post_url = format!("https://x.com/i/status/{id}");
    match ytdlp_json(&post_url).await {
        Ok(raw) => match parser::parse_ytdlp(&raw) {
            Ok(post) => return Ok(Extracted { post, source: "yt-dlp", partial: true, raw_json: raw }),
            Err(e) => tried.push(format!("yt-dlp: {}", describe(&e))),
        },
        Err(e) => tried.push(format!("yt-dlp: {e}")),
    }

    let oembed = format!("https://publish.x.com/oembed?omit_script=true&dnt=true&url={}", encode(&post_url));
    match get(&client, &oembed).await {
        Ok(raw) => match parser::parse_oembed(&raw, id) {
            Ok(post) => return Ok(Extracted { post, source: "oembed", partial: true, raw_json: raw }),
            Err(e) => tried.push(format!("oEmbed: {}", describe(&e))),
        },
        Err(e) => tried.push(format!("oEmbed: {e}")),
    }

    // GraphQL y oEmbed sin red a la vez: el problema es la conexión, no el post
    let offline = tried.iter().filter(|t| t.starts_with("graphql: network") || t.starts_with("oEmbed: network")).count() == 2;
    Err(fail_with(if offline { "offline" } else { "post_unavailable" }, tried.join(" · ")))
}

async fn extract_article(client: &reqwest::Client, id: &str) -> Result<Option<Extracted>, String> {
    let raw = get(client, &format!("https://api.fxtwitter.com/status/{id}")).await?;
    let article = parse_fxtwitter_article(&raw, id).map_err(|e| describe(&e))?;
    Ok(article.map(|(post, partial, _)| Extracted { post, source: ARTICLE_SOURCE, partial, raw_json: raw }))
}

/// Post por la API de la propia web de X como invitado (sin cuenta): token de invitado y consulta
/// `TweetResultByRestId`. Devuelve el JSON ya con la forma de syndication (ver `parser::graphql_to_syndication`).
/// Mismo arreglo que FeedVault 2.0.2. Cualquier fallo (403, 429, id retirado) → siguiente fuente.
async fn graphql(client: &reqwest::Client, id: &str) -> Result<String, String> {
    // ponytail: un token de invitado por post (2 peticiones); guardarlo unas horas si X limita activate.json.
    let res = client.post(format!("{X_API}/1.1/guest/activate.json")).bearer_auth(WEB_BEARER).send().await
        .map_err(|e| fail_with("network", e))?;
    if !res.status().is_success() {
        return Err(fail_with("http", res.status()));
    }
    let guest: serde_json::Value = res.json().await.map_err(|e| fail_with("network", e))?;
    let guest = guest["guest_token"].as_str().ok_or("no guest token")?;
    let variables = format!(r#"{{"tweetId":"{id}","withCommunity":false,"includePromotedContent":false,"withVoice":false}}"#);
    let res = client.get(format!("{X_API}/graphql/{QUERY_ID}/TweetResultByRestId"))
        .query(&[("variables", variables.as_str()), ("features", FEATURES)])
        .bearer_auth(WEB_BEARER)
        .header("x-guest-token", guest)
        .send().await
        .map_err(|e| fail_with("network", e))?;
    if !res.status().is_success() {
        return Err(fail_with("http", res.status()));
    }
    let raw = res.text().await.map_err(|e| fail_with("network", e))?;
    parser::graphql_to_syndication(&raw).map_err(|e| describe(&e))
}

const X_API: &str = "https://api.x.com";
/// Token público que la web de X lleva en su JavaScript (lo usan yt-dlp y gallery-dl); no es una cuenta.
const WEB_BEARER: &str = "AAAAAAAAAAAAAAAAAAAAANRILgAAAAAAnNwIzUejRCOuH5E6I8xnZz4puTs%3D1Zv7ttfk8LF81IUq16cHjhLTvJu4FA33AGWWjCpTnA";
/// Id de la consulta: si X lo retira responde 4xx y se pasa a la siguiente fuente. El nuevo está en el JS de x.com.
const QUERY_ID: &str = "Xl5pC_lBk_gcO2ItU39DQw";
const FEATURES: &str = r#"{"longform_notetweets_consumption_enabled":true,"articles_preview_enabled":true,"responsive_web_twitter_article_tweet_consumption_enabled":true}"#;

async fn get(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let res = client.get(url).send().await.map_err(|e| fail_with("network", e))?;
    let status = res.status();
    if !status.is_success() {
        return Err(fail_with("http", status));
    }
    res.text().await.map_err(|e| fail_with("network", e))
}

/// yt-dlp empaquetado junto al ejecutable (sidecar de Tauri) o, si no está, el del PATH.
/// El sidecar se llama `mirlo-yt-dlp` para no chocar con el paquete `yt-dlp` del sistema en /usr/bin.
pub fn ytdlp_binary() -> PathBuf {
    let exe = if cfg!(windows) { ".exe" } else { "" };
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|dir| dir.join(format!("mirlo-yt-dlp{exe}"))))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(format!("yt-dlp{exe}")))
}

async fn ytdlp_json(post_url: &str) -> Result<String, String> {
    let url = post_url.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let out = std::process::Command::new(ytdlp_binary())
            .args(["--dump-json", "--no-warnings", "--no-playlist", "--socket-timeout", "15", &url])
            .output()
            .map_err(|e| format!("cannot run ({e})"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(err.lines().last().unwrap_or("failed").to_string());
        }
        String::from_utf8(out.stdout).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn describe(e: &ParseError) -> String {
    match e {
        // detalle técnico (va dentro de post_unavailable): en inglés neutro, no se traduce
        ParseError::Empty => "empty response".into(),
        ParseError::Tombstone => "removed".into(),
        ParseError::Malformed(m) => format!("unexpected format ({m})"),
    }
}

/// Codificación mínima para meter una URL dentro de un parámetro de query
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prueba contra X de verdad: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn live_chain_reads_first_tweet() {
        let got = tauri::async_runtime::block_on(extract("20")).unwrap();
        assert_eq!(got.source, "graphql");
        assert_eq!(got.post.text, "just setting up my twttr");
    }

    #[test]
    #[ignore]
    fn live_long_post_gets_full_text() {
        let got = tauri::async_runtime::block_on(extract("1969515038512926823")).unwrap();
        assert_eq!(got.source, "graphql");
        assert!(!got.partial);
        assert!(got.post.text.ends_with("shell.turso.tech"), "{}", got.post.text);
    }

    #[test]
    #[ignore]
    fn live_missing_post_is_a_clear_error() {
        let err = tauri::async_runtime::block_on(extract("1")).unwrap_err();
        assert!(err.starts_with("post_unavailable: "), "{err}");
    }
}
