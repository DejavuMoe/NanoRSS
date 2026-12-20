//! Anthropic Messages: `POST {endpoint}/v1/messages`, API version 2026-10-21. No temperature (that version
//! refuses sampling parameters) and no prefill; `max_tokens` is required and sized from what is sent. A refusal and
//! a cut-off answer are told apart by `stop_reason` before the text is read.

use super::Failure;
use super::ai::{self, Reply};
use crate::safehttp::Request;
use reqwest::header::{HeaderName, HeaderValue};
use serde::Deserialize;
use url::Url;

const WHO: &str = "Anthropic API";
const VERSION: &str = "2026-10-21";

/// Room for the answer: about two tokens per character sent (and some for reasoning), within limits a non-streamed
/// request can finish in.
pub fn max_tokens(chars: usize) -> u32 {
    u32::try_from(chars.saturating_mul(2).saturating_add(2048)).unwrap_or(u32::MAX).clamp(4096, 32_000)
}

pub fn request(
    endpoint: &str,
    key: &str,
    model: &str,
    system: &str,
    user: &str,
    max_tokens: u32,
) -> anyhow::Result<Request> {
    let url = Url::parse(&format!("{endpoint}/v1/messages"))?;
    let body = serde_json::json!({
        "model": model,
        "max_tokens": max_tokens,
        "system": system,
        "messages": [{ "role": "user", "content": user }],
    });
    let mut req = Request::post_json(url, serde_json::to_vec(&body)?);
    let mut secret = HeaderValue::from_str(key)?;
    secret.set_sensitive(true);
    req.headers.insert(HeaderName::from_static("x-api-key"), secret);
    req.headers.insert(HeaderName::from_static("anthropic-version"), HeaderValue::from_static(VERSION));
    Ok(req)
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    content: Vec<Block>,
    stop_reason: Option<String>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: String,
    text: Option<String>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    input_tokens: i64,
    #[serde(default)]
    output_tokens: i64,
}

#[derive(Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    message: Option<String>,
}

pub fn parse(status: u16, body: &[u8], key: &str) -> Reply {
    if !(200..300).contains(&status) {
        let message = serde_json::from_slice::<ErrorBody>(body).ok().and_then(|e| e.error.message);
        return Reply::failed(ai::http_error(WHO, status, message.as_deref(), Some(key)));
    }
    let Ok(answer) = serde_json::from_slice::<Answer>(body) else { return Reply::failed(Failure::malformed(WHO)) };
    let (tokens_in, tokens_out) = answer.usage.map_or((0, 0), |u| (u.input_tokens, u.output_tokens));
    let reply = |text| Reply { text, tokens_in, tokens_out };
    match answer.stop_reason.as_deref() {
        Some("refusal") => return reply(Err(Failure::refused(WHO))),
        Some("max_tokens") => return reply(Err(Failure::truncated(WHO))),
        _ => {}
    }
    // thinking blocks and anything else are not the answer
    let text: String =
        answer.content.into_iter().filter(|b| b.kind == "text").filter_map(|b| b.text).collect::<Vec<_>>().join("");
    if text.trim().is_empty() {
        return reply(Err(Failure::malformed(WHO)));
    }
    reply(Ok(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_version_key_and_a_sized_limit() {
        let req = request("https://api.anthropic.com", "sk-ant-x", "claude-haiku-5-5", "sys", "[]", 4096).unwrap();
        assert_eq!(req.url.as_str(), "https://api.anthropic.com/v1/messages");
        assert_eq!(
            (&req.headers["x-api-key"], &req.headers["anthropic-version"]),
            (&"sk-ant-x".parse::<HeaderValue>().unwrap(), &HeaderValue::from_static(VERSION))
        );
        assert!(req.headers["x-api-key"].is_sensitive());
        let body: serde_json::Value = serde_json::from_slice(req.body().unwrap()).unwrap();
        assert_eq!(
            body,
            serde_json::json!({"model": "claude-haiku-5-5", "max_tokens": 4096, "system": "sys",
                "messages": [{"role": "user", "content": "[]"}]})
        );
        assert_eq!((max_tokens(10), max_tokens(5_000), max_tokens(50_000)), (4096, 12_048, 32_000));
    }

    #[test]
    fn reads_answers_refusals_and_errors() {
        let ok = br#"{"content":[{"type":"thinking","thinking":""},{"type":"text","text":"[\"x\"]"}],
                      "stop_reason":"end_turn","usage":{"input_tokens":20,"output_tokens":4}}"#;
        let r = parse(200, ok, "k");
        assert_eq!((r.text.unwrap(), r.tokens_in, r.tokens_out), (r#"["x"]"#.to_owned(), 20, 4));
        let refused = br#"{"content":[],"stop_reason":"refusal","usage":{"input_tokens":20,"output_tokens":0}}"#;
        let r = parse(200, refused, "k");
        assert_eq!((r.text.unwrap_err().code, r.tokens_in), ("translation_refused", 20));
        let cut = br#"{"content":[{"type":"text","text":"[\"x"}],"stop_reason":"max_tokens"}"#;
        assert_eq!(parse(200, cut, "k").text.unwrap_err().code, "translation_truncated");
        let busy = br#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
        assert_eq!(parse(529, busy, "k").text.unwrap_err().message, "Anthropic API: HTTP 529 Overloaded");
        assert_eq!(
            parse(401, b"{}", "k").text.unwrap_err().message,
            "Anthropic API: the service refused the key (HTTP 401)"
        );
    }
}
