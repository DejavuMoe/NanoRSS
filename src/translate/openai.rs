//! OpenAI-compatible Chat Completions: `POST {endpoint}/chat/completions`. Only the model and the two messages
//! are sent: no `max_tokens` (reasoning models refuse it), no temperature, no structured-output format (support
//! varies between services); the answer is checked here.

use super::Failure;
use super::ai::{self, Reply};
use crate::safehttp::Request;
use reqwest::header::{AUTHORIZATION, HeaderValue};
use serde::Deserialize;
use url::Url;

const WHO: &str = "OpenAI-compatible service";

pub fn request(endpoint: &str, key: Option<&str>, model: &str, system: &str, user: &str) -> anyhow::Result<Request> {
    let url = Url::parse(&format!("{endpoint}/chat/completions"))?;
    let body = serde_json::json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user },
        ],
    });
    let mut req = Request::post_json(url, serde_json::to_vec(&body)?);
    if let Some(key) = key {
        let mut auth = HeaderValue::from_str(&format!("Bearer {key}"))?;
        auth.set_sensitive(true);
        req.headers.insert(AUTHORIZATION, auth);
    }
    Ok(req)
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Choice {
    message: Option<Message>,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct Message {
    content: Option<String>,
    refusal: Option<String>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    prompt_tokens: i64,
    #[serde(default)]
    completion_tokens: i64,
}

#[derive(Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    message: Option<String>,
}

pub fn parse(status: u16, body: &[u8], key: Option<&str>) -> Reply {
    if !(200..300).contains(&status) {
        let message = serde_json::from_slice::<ErrorBody>(body).ok().and_then(|e| e.error.message);
        return Reply::failed(ai::http_error(WHO, status, message.as_deref(), key));
    }
    let Ok(answer) = serde_json::from_slice::<Answer>(body) else { return Reply::failed(Failure::malformed(WHO)) };
    let (tokens_in, tokens_out) = answer.usage.map_or((0, 0), |u| (u.prompt_tokens, u.completion_tokens));
    let reply = |text| Reply { text, tokens_in, tokens_out };
    let Some(choice) = answer.choices.into_iter().next() else { return reply(Err(Failure::malformed(WHO))) };
    let message = choice.message.unwrap_or(Message { content: None, refusal: None });
    match choice.finish_reason.as_deref() {
        Some("length") => return reply(Err(Failure::truncated(WHO))),
        Some("content_filter") => return reply(Err(Failure::refused(WHO))),
        _ => {}
    }
    if message.refusal.is_some_and(|r| !r.trim().is_empty()) {
        return reply(Err(Failure::refused(WHO)));
    }
    match message.content {
        Some(text) if !text.trim().is_empty() => reply(Ok(text)),
        _ => reply(Err(Failure::malformed(WHO))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_the_model_and_two_messages_only() {
        let req = request("https://api.example.com/v1", Some("sk-test"), "m-1", "sys", r#"["a"]"#).unwrap();
        assert_eq!(req.url.as_str(), "https://api.example.com/v1/chat/completions");
        assert_eq!(req.headers[AUTHORIZATION], "Bearer sk-test");
        assert!(req.headers[AUTHORIZATION].is_sensitive());
        let body: serde_json::Value = serde_json::from_slice(req.body().unwrap()).unwrap();
        assert_eq!(
            body,
            serde_json::json!({"model": "m-1", "messages": [
                {"role": "system", "content": "sys"}, {"role": "user", "content": "[\"a\"]"}]})
        );
        let local = request("http://127.0.0.1:11434/v1", None, "m", "s", "u").unwrap();
        assert!(!local.headers.contains_key(AUTHORIZATION));
    }

    #[test]
    fn reads_answers_refusals_and_errors() {
        let ok = br#"{"choices":[{"message":{"content":"[\"x\"]"},"finish_reason":"stop"}],
                      "usage":{"prompt_tokens":12,"completion_tokens":3}}"#;
        let r = parse(200, ok, None);
        assert_eq!((r.text.unwrap(), r.tokens_in, r.tokens_out), (r#"["x"]"#.to_owned(), 12, 3));
        let cut = br#"{"choices":[{"message":{"content":"[\"x"},"finish_reason":"length"}],"usage":{"prompt_tokens":5,"completion_tokens":9}}"#;
        let r = parse(200, cut, None);
        assert_eq!((r.text.unwrap_err().code, r.tokens_out), ("translation_truncated", 9));
        let no = br#"{"choices":[{"message":{"content":null,"refusal":"I can't"},"finish_reason":"stop"}]}"#;
        assert_eq!(parse(200, no, None).text.unwrap_err().code, "translation_refused");
        let filtered = br#"{"choices":[{"message":{"content":""},"finish_reason":"content_filter"}]}"#;
        assert_eq!(parse(200, filtered, None).text.unwrap_err().code, "translation_refused");
        assert_eq!(parse(200, b"{}", None).text.unwrap_err().code, "translation_failed");
        let bad = br#"{"error":{"message":"Incorrect API key provided: sk-secret1234"}}"#;
        assert_eq!(
            parse(401, bad, Some("sk-secret1234")).text.unwrap_err().message,
            "OpenAI-compatible service: the service refused the key (HTTP 401)"
        );
        let busy = br#"{"error":{"message":"Rate limit reached for sk-secret1234"}}"#;
        assert_eq!(
            parse(429, busy, Some("sk-secret1234")).text.unwrap_err().message,
            "OpenAI-compatible service: HTTP 429 Rate limit reached for ***"
        );
        assert_eq!(parse(502, b"<html>", None).text.unwrap_err().message, "OpenAI-compatible service: HTTP 502");
    }
}
