//! Client streaming cho giao thức chat-completions.

use futures_util::StreamExt;
use gfw_core::{Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize)]
pub struct Turn {
    pub role: &'static str,
    pub content: String,
}

#[derive(Debug, PartialEq)]
pub enum Delta {
    Text(String),
    /// Model đang suy luận. Nội dung suy luận không được chuyển ra ngoài lớp này.
    Thinking,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Dừng vì hết ngữ cảnh chứ không phải vì đã trả lời xong.
    pub truncated: bool,
    pub tokens: u32,
    pub tokens_per_sec: f32,
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    choices: Vec<Choice>,
    timings: Option<Timings>,
    error: Option<ApiError>,
}
#[derive(Deserialize)]
struct Choice {
    #[serde(default)]
    delta: Piece,
    finish_reason: Option<String>,
}
#[derive(Default, Deserialize)]
struct Piece {
    content: Option<String>,
    reasoning_content: Option<String>,
}
#[derive(Deserialize)]
struct Timings {
    predicted_n: u32,
    predicted_per_second: f32,
}
#[derive(Deserialize)]
struct ApiError {
    message: String,
}

#[derive(Default)]
struct SseParser {
    buf: Vec<u8>,
    outcome: Outcome,
    finished: bool,
}

/// Một dòng SSE hợp lệ nhỏ hơn mức này rất nhiều; vượt mức nghĩa là engine hỏng.
const MAX_LINE: usize = 4 << 20;

impl SseParser {
    /// Nhận byte thô. Ký tự UTF-8 bị cắt giữa hai gói vẫn đúng vì chỉ giải mã theo dòng đủ.
    fn feed(&mut self, bytes: &[u8], mut on: impl FnMut(Delta)) -> Result<()> {
        self.buf.extend_from_slice(bytes);
        let mut start = 0;
        while let Some(len) = self.buf[start..].iter().position(|b| *b == b'\n') {
            let line = self.buf[start..start + len].trim_ascii();
            start += len + 1;
            let Some(data) = line.strip_prefix(b"data:") else { continue };
            let data = data.trim_ascii();
            if data == b"[DONE]" {
                self.finished = true;
                continue;
            }
            let chunk: Chunk = serde_json::from_slice(data).map_err(|e| Error::Engine(e.to_string()))?;
            if let Some(e) = chunk.error {
                return Err(Error::Engine(e.message));
            }
            if let Some(t) = chunk.timings {
                self.outcome.tokens = t.predicted_n;
                self.outcome.tokens_per_sec = t.predicted_per_second;
            }
            for c in chunk.choices {
                if c.delta.reasoning_content.is_some_and(|r| !r.is_empty()) {
                    on(Delta::Thinking);
                }
                if let Some(text) = c.delta.content.filter(|t| !t.is_empty()) {
                    on(Delta::Text(text));
                }
                if let Some(reason) = c.finish_reason {
                    self.finished = true;
                    self.outcome.truncated = reason == "length";
                }
            }
        }
        self.buf.drain(..start);
        if self.buf.len() > MAX_LINE {
            return Err(Error::Engine("response line is too long".into()));
        }
        Ok(())
    }
}

/// Bỏ future này là hủy: kết nối đóng và engine ngừng sinh token.
pub async fn stream(
    client: &reqwest::Client,
    base: &str,
    key: &str,
    turns: &[Turn],
    max_tokens: usize,
    thinking: bool,
    mut on: impl FnMut(Delta),
) -> Result<Outcome> {
    let body = serde_json::json!({
        "messages": turns,
        "stream": true,
        "max_tokens": max_tokens,
        "chat_template_kwargs": { "enable_thinking": thinking },
    });
    let resp = client
        .post(format!("{base}/v1/chat/completions"))
        .bearer_auth(key)
        .json(&body)
        .send()
        .await
        .map_err(|e| Error::Engine(e.without_url().to_string()))?;
    if !resp.status().is_success() {
        let status = resp.status();
        #[derive(Deserialize)]
        struct Body {
            error: ApiError,
        }
        let detail = resp.json::<Body>().await.map_or_else(|_| status.to_string(), |b| b.error.message);
        return Err(Error::Engine(detail));
    }
    let mut parser = SseParser::default();
    let mut bytes = resp.bytes_stream();
    while let Some(chunk) = bytes.next().await {
        parser.feed(&chunk.map_err(|e| Error::Engine(e.without_url().to_string()))?, &mut on)?;
    }
    if !parser.finished {
        return Err(Error::Engine("the response ended early".into()));
    }
    Ok(parser.outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = concat!(
        ": ping\n\n",
        "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":null}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"bí mật\"}}]}\r\n\r\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"Tiếng \"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"Việt ổn\"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}],\"timings\":{\"predicted_n\":7,\"predicted_per_second\":12.5}}\n\n",
        "data: [DONE]\n\n",
    );

    #[test]
    fn any_packet_split_gives_the_same_text() {
        for size in 1..60 {
            let (mut p, mut text, mut thinking) = (SseParser::default(), String::new(), 0);
            for part in SAMPLE.as_bytes().chunks(size) {
                p.feed(part, |d| match d {
                    Delta::Text(t) => text += &t,
                    Delta::Thinking => thinking += 1,
                })
                .unwrap();
            }
            assert_eq!((text.as_str(), thinking), ("Tiếng Việt ổn", 1), "gói {size} byte");
            assert!(p.finished);
            assert_eq!(p.outcome, Outcome { truncated: true, tokens: 7, tokens_per_sec: 12.5 });
        }
    }

    #[test]
    fn engine_errors_surface() {
        let mut p = SseParser::default();
        let r = p.feed(b"data: {\"error\":{\"message\":\"boom\"}}\n", |_| {});
        assert!(matches!(r, Err(Error::Engine(m)) if m == "boom"));
    }
}
