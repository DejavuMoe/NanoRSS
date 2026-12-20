//! Azure AI Translator, Text Translation v3.0: one POST of the title and the body, `textType=html`.
//! <https://learn.microsoft.com/azure/ai-services/translator/text-translation/reference/v3/translate>

use super::Failure;
use crate::safehttp::Request;
use reqwest::header::{HeaderName, HeaderValue};
use serde::Deserialize;
use url::Url;

pub const DEFAULT_ENDPOINT: &str = "https://api.cognitive.microsofttranslator.com/";

/// The request for `texts` (HTML), into `target`.
pub fn request(base: &Url, key: &str, region: Option<&str>, target: &str, texts: &[&str]) -> anyhow::Result<Request> {
    let mut url = base.join("translate")?;
    url.query_pairs_mut().append_pair("api-version", "3.0").append_pair("to", target).append_pair("textType", "html");
    let body: Vec<serde_json::Value> = texts.iter().map(|t| serde_json::json!({ "Text": t })).collect();
    let mut req = Request::post_json(url, serde_json::to_vec(&body)?);
    let mut secret = HeaderValue::from_str(key)?;
    secret.set_sensitive(true);
    req.headers.insert(HeaderName::from_static("ocp-apim-subscription-key"), secret);
    if let Some(region) = region {
        req.headers.insert(HeaderName::from_static("ocp-apim-subscription-region"), HeaderValue::from_str(region)?);
    }
    Ok(req)
}

#[derive(Deserialize)]
struct Item {
    translations: Vec<Text>,
}

#[derive(Deserialize)]
struct Text {
    text: String,
}

#[derive(Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    code: i64,
    message: String,
}

/// The translations, one per text sent, or what Azure said was wrong.
pub fn parse(status: u16, body: &[u8], sent: usize) -> Result<Vec<String>, Failure> {
    if !(200..300).contains(&status) {
        let detail = match serde_json::from_slice::<ErrorBody>(body) {
            Ok(e) => format!("{} {}", e.error.code, e.error.message.chars().take(200).collect::<String>()),
            Err(_) => format!("HTTP {status}"),
        };
        return Err(Failure::rejected(format!("Azure Translator: {detail}")));
    }
    let items: Vec<Item> = serde_json::from_slice(body).map_err(|_| Failure::malformed("Azure Translator"))?;
    let texts: Vec<String> =
        items.into_iter().filter_map(|i| i.translations.into_iter().next().map(|t| t.text)).collect();
    if texts.len() != sent {
        return Err(Failure::malformed("Azure Translator"));
    }
    Ok(texts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_one_html_request() {
        let base = Url::parse(DEFAULT_ENDPOINT).unwrap();
        let req = request(&base, "k3y", Some("eastasia"), "zh-Hans", &["Title", "<p>Body</p>"]).unwrap();
        assert_eq!(
            req.url.as_str(),
            "https://api.cognitive.microsofttranslator.com/translate?api-version=3.0&to=zh-Hans&textType=html"
        );
        assert_eq!(req.headers["ocp-apim-subscription-key"], "k3y");
        assert!(req.headers["ocp-apim-subscription-key"].is_sensitive());
        assert_eq!(req.headers["ocp-apim-subscription-region"], "eastasia");
        let global = request(&base, "k3y", None, "ja", &["x"]).unwrap();
        assert!(!global.headers.contains_key("ocp-apim-subscription-region"));
    }

    #[test]
    fn reads_translations_and_errors() {
        let ok =
            r#"[{"detectedLanguage":{"language":"en","score":1.0},"translations":[{"text":"标题","to":"zh-Hans"}]},
                      {"translations":[{"text":"<p>正文</p>","to":"zh-Hans"}]}]"#
                .as_bytes();
        assert_eq!(parse(200, ok, 2).unwrap(), ["标题", "<p>正文</p>"]);
        assert!(parse(200, ok, 3).is_err(), "one translation per text, or none");
        assert!(parse(200, b"<html>", 2).is_err());
        let limited = br#"{"error":{"code":429000,"message":"The server rejected the request because the client has exceeded request limits."}}"#;
        let err = parse(429, limited, 2).unwrap_err();
        assert_eq!(err.code, "translation_failed");
        assert!(err.message.starts_with("Azure Translator: 429000 The server rejected"), "{}", err.message);
        assert_eq!(parse(503, b"", 2).unwrap_err().message, "Azure Translator: HTTP 503");
    }
}
