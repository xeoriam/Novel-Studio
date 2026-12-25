//! Local AI via Ollama HTTP API (localhost only). Real detection only:
//! if Ollama is not running we report "not connected", never fake a status.
//!
//! v0.7.0: streaming generation (`/api/generate` with `stream: true`,
//! NDJSON over chunked HTTP), per-call timeouts, cooperative
//! cancellation, `/api/tags` model listing, and the degraded-mode
//! classification the UI shows when no model is available.

use anyhow::{Result, bail};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const OLLAMA_ADDR: &str = "127.0.0.1:11434";

/// Error message used when the user cancels a generation / index job.
pub const CANCELLED_MSG: &str = "已取消（用户中止）";

#[derive(Clone, Debug)]
pub enum OllamaStatus {
    NotChecked,
    NotConnected(String),
    Connected { models: Vec<String> },
}

/// Degraded-mode classification (v0.7.0): without a usable model the
/// app is in 「本地规则模式」 — checks, lexical retrieval and statistics
/// keep working, AI buttons explain how to enable a model instead of
/// dumping an error.
#[derive(Clone, Debug, PartialEq)]
pub enum AiMode {
    /// No model available: local rules only.
    LocalRules,
    /// Ollama reachable but no model pulled yet.
    ConnectedNoModel,
    /// A writing model is ready.
    Ready { model: String },
}

impl AiMode {
    pub fn label(&self) -> String {
        match self {
            AiMode::LocalRules => "本地规则模式（无模型）".to_string(),
            AiMode::ConnectedNoModel => "本地规则模式（Ollama 已连接，未拉取模型）".to_string(),
            AiMode::Ready { model } => format!("AI 已就绪 · {model}"),
        }
    }
    pub fn is_local_rules(&self) -> bool {
        !matches!(self, AiMode::Ready { .. })
    }
}

/// Classify the current mode from the detection status and the user's
/// selected writing model (empty = first available).
pub fn ai_mode(status: &OllamaStatus, selected_model: &str) -> AiMode {
    match status {
        OllamaStatus::Connected { models } if !models.is_empty() => {
            let model = if models.iter().any(|m| m == selected_model) {
                selected_model.to_string()
            } else {
                models[0].clone()
            };
            AiMode::Ready { model }
        }
        OllamaStatus::Connected { .. } => AiMode::ConnectedNoModel,
        _ => AiMode::LocalRules,
    }
}

/// Steps to enable AI, shown instead of an error stack in local-rules
/// mode. `embed_model` is the configured embedding model name.
pub fn enable_ai_steps(addr: &str, embed_model: &str) -> String {
    format!(
        "当前为本地规则模式：检查、词法检索与统计照常可用，AI 生成需要本地模型。启用步骤：1) 安装并启动 Ollama（ollama serve，地址 {addr}）；2) 拉取写作模型，如 ollama pull qwen3:4b；3) 语义检索另需 ollama pull {embed_model}；4) 回到 AI 页点「检测 Ollama 状态」，再在模型列表里选择写作/embedding 模型。"
    )
}

pub fn normalize_addr(addr: &str) -> String {
    let a = addr.trim().trim_start_matches("http://").trim_start_matches("https://").trim_end_matches('/');
    if a.is_empty() { OLLAMA_ADDR.to_string() } else { a.to_string() }
}

fn http_request_at(addr: &str, method: &str, path: &str, body: Option<&str>, timeout_secs: u64) -> Result<String> {
    let addr = normalize_addr(addr);
    let mut stream = TcpStream::connect_timeout(&addr.parse()?, Duration::from_secs(2))?;
    stream.set_read_timeout(Some(Duration::from_secs(timeout_secs)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let body = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes())?;
    let mut resp = String::new();
    stream.read_to_string(&mut resp)?;
    let Some(pos) = resp.find("\r\n\r\n") else {
        bail!("Ollama 响应格式异常");
    };
    let (head, payload) = resp.split_at(pos + 4);
    if !head.contains(" 200") {
        bail!("Ollama HTTP 错误: {}", head.lines().next().unwrap_or(""));
    }
    // Handle chunked transfer encoding crudely if present.
    if head.to_lowercase().contains("transfer-encoding: chunked") {
        return Ok(dechunk(payload));
    }
    Ok(payload.to_string())
}

fn dechunk(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    loop {
        let Some(nl) = rest.find("\r\n") else { break };
        let size = usize::from_str_radix(rest[..nl].trim(), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        let start = nl + 2;
        let end = (start + size).min(rest.len());
        out.push_str(&rest[start..end]);
        rest = &rest[(end + 2).min(rest.len())..];
    }
    if out.is_empty() { s.to_string() } else { out }
}

/// Parse a `/api/tags` payload into model names.
pub fn parse_tags(payload: &str) -> Vec<String> {
    serde_json::from_str::<serde_json::Value>(payload)
        .ok()
        .and_then(|v| {
            v.get("models")?.as_array().map(|arr| {
                arr.iter()
                    .filter_map(|m| m.get("name")?.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default()
}

/// List locally pulled models via `/api/tags` (model-switch UI).
pub fn list_models_at(addr: &str) -> Result<Vec<String>> {
    let payload = http_request_at(addr, "GET", "/api/tags", None, 5)?;
    Ok(parse_tags(&payload))
}

pub fn check_ollama_at(addr: &str) -> OllamaStatus {
    match list_models_at(addr) {
        Ok(models) => OllamaStatus::Connected { models },
        Err(e) => OllamaStatus::NotConnected(format!("{e}")),
    }
}

/// Detailed local model list (R-28 model management page):
/// name/size/params/quantization/availability/last-checked;
/// context length filled per model via /api/show when reported.
pub fn list_models_detailed_at(addr: &str) -> Result<Vec<crate::ai::depth::ModelInfo>> {
    let payload = http_request_at(addr, "GET", "/api/tags", None, 5)?;
    let mut models = crate::ai::depth::parse_tags_detailed(
        &payload, crate::store::now_secs());
    for m in &mut models {
        m.context_length = model_context_at(addr, &m.name).unwrap_or(0);
    }
    Ok(models)
}

/// Context length from /api/show (0 = server did not report).
pub fn model_context_at(addr: &str, model: &str) -> Result<i64> {
    let body = serde_json::json!({"name": model}).to_string();
    let payload = http_request_at(addr, "POST", "/api/show", Some(&body), 5)?;
    Ok(crate::ai::depth::parse_show_context(&payload))
}

/// Non-streaming generation with a caller-chosen timeout (seconds).
pub fn generate_at_timeout(addr: &str, model: &str, prompt: &str, timeout_secs: u64) -> Result<String> {
    generate_at_options(addr, model, prompt, timeout_secs, None, None)
}

/// Generation with task-binding parameters (temperature /
/// context limit) for multi-candidate + bound tasks (R-27/R-28).
pub fn generate_at_options(addr: &str, model: &str, prompt: &str,
                           timeout_secs: u64, temperature: Option<f64>,
                           context_limit: Option<usize>) -> Result<String> {
    let mut options = serde_json::json!({});
    if let Some(t) = temperature { options["temperature"] = serde_json::json!(t); }
    if let Some(c) = context_limit { options["num_ctx"] = serde_json::json!(c); }
    let body = serde_json::json!({"model": model, "prompt": prompt,
        "stream": false, "options": options}).to_string();
    let payload = http_request_at(addr, "POST", "/api/generate", Some(&body), timeout_secs.max(1))?;
    let v: serde_json::Value = serde_json::from_str(&payload)?;
    if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
        bail!("Ollama 错误: {err}");
    }
    let text = v.get("response").and_then(|r| r.as_str()).unwrap_or("").trim().to_string();
    if text.is_empty() { bail!("模型返回为空"); }
    Ok(text)
}

/// Real embedding via Ollama /api/embeddings with a per-chunk
/// timeout. Returns the raw vector; errors (model missing / server
/// down / timeout) are surfaced honestly — never fabricate vectors.
pub fn embed_at_timeout(addr: &str, model: &str, input: &str, timeout_secs: u64) -> Result<Vec<f32>> {
    let body = serde_json::json!({"model": model, "prompt": input}).to_string();
    let payload = http_request_at(addr, "POST", "/api/embeddings", Some(&body), timeout_secs.max(1))
        .map_err(|e| {
            if e.downcast_ref::<std::io::Error>()
                .map(|io| matches!(io.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut))
                .unwrap_or(false)
            {
                anyhow::anyhow!("embedding 超时（>{} 秒）", timeout_secs.max(1))
            } else {
                e
            }
        })?;
    parse_embedding(&payload)
}

pub fn parse_embedding(payload: &str) -> Result<Vec<f32>> {
    let v: serde_json::Value = serde_json::from_str(payload)?;
    // /api/embeddings -> {"embedding":[...]}; newer /api/embed -> {"embeddings":[[...]]}
    let arr = v.get("embedding").and_then(|e| e.as_array())
        .or_else(|| v.get("embeddings").and_then(|e| e.as_array())
            .and_then(|a| a.first()).and_then(|e| e.as_array()))
        .ok_or_else(|| anyhow::anyhow!("Ollama 响应中没有 embedding 向量（模型是否支持 embeddings？）"))?;
    let vec: Vec<f32> = arr.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect();
    if vec.is_empty() || vec.len() != arr.len() { bail!("embedding 向量为空或含非数值"); }
    Ok(vec)
}

// ---- streaming generation (v0.7.0) ----

/// Parse one NDJSON line from a streaming `/api/generate` response.
/// Returns (delta text, done). Empty lines yield ("", false).
pub fn parse_stream_line(line: &str) -> Result<(String, bool)> {
    let line = line.trim();
    if line.is_empty() {
        return Ok((String::new(), false));
    }
    let v: serde_json::Value = serde_json::from_str(line)?;
    if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
        bail!("Ollama 错误: {err}");
    }
    let delta = v
        .get("response")
        .and_then(|r| r.as_str())
        .unwrap_or("")
        .to_string();
    let done = v.get("done").and_then(|d| d.as_bool()).unwrap_or(false);
    Ok((delta, done))
}

/// Incremental HTTP chunked-transfer decoder: feed raw bytes as they
/// arrive, get back decoded payload bytes. Handles chunk-size lines,
/// extensions and the terminating 0-chunk split across reads.
#[derive(Default)]
pub struct ChunkedDecoder {
    buf: Vec<u8>,
    remaining: Option<usize>, // bytes left in current chunk; None = reading size line
    finished: bool,
}

impl ChunkedDecoder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_finished(&self) -> bool {
        self.finished
    }
    pub fn feed(&mut self, data: &[u8]) -> Vec<u8> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            if self.finished {
                break;
            }
            match self.remaining {
                None => {
                    // need a full size line ending in \r\n (or \n)
                    let Some(nl) = self.buf.iter().position(|b| *b == b'\n') else {
                        break;
                    };
                    let line: Vec<u8> = self.buf.drain(..=nl).collect();
                    let text = String::from_utf8_lossy(&line);
                    let size_str = text.trim().split(';').next().unwrap_or("").trim();
                    let size = usize::from_str_radix(size_str, 16).unwrap_or(0);
                    if size == 0 {
                        self.finished = true;
                        break;
                    }
                    self.remaining = Some(size);
                }
                Some(rem) => {
                    if self.buf.is_empty() {
                        break;
                    }
                    let take = rem.min(self.buf.len());
                    out.extend_from_slice(&self.buf[..take]);
                    self.buf.drain(..take);
                    let left = rem - take;
                    if left > 0 {
                        self.remaining = Some(left);
                        break;
                    }
                    // chunk payload done; consume the trailing CRLF
                    // (may arrive split: wait until we see \n or 2 bytes)
                    if self.buf.len() < 2 && !self.buf.contains(&b'\n') {
                        self.remaining = Some(0);
                        break;
                    }
                    if self.buf.starts_with(b"\r\n") {
                        self.buf.drain(..2);
                    } else if self.buf.starts_with(b"\n") {
                        self.buf.drain(..1);
                    }
                    self.remaining = None;
                }
            }
        }
        // remaining == Some(0) means "waiting for chunk trailing CRLF";
        // normalize once it has arrived.
        if self.remaining == Some(0) {
            if self.buf.starts_with(b"\r\n") {
                self.buf.drain(..2);
                self.remaining = None;
            } else if self.buf.starts_with(b"\n") {
                self.buf.drain(..1);
                self.remaining = None;
            }
        }
        out
    }
}

/// Whether a failed streaming attempt should fall back to one
/// non-streaming call: only when nothing was received yet and the user
/// did not cancel (a partial stream is shown as-is, never silently
/// regenerated).
pub fn should_fallback_to_non_stream(received_any: bool, cancelled: bool) -> bool {
    !received_any && !cancelled
}

/// Streaming generation: POST `/api/generate` with `stream: true`,
/// read NDJSON lines as they arrive and hand each delta to `on_delta`
/// (the UI forwards them through a channel for incremental display).
/// `cancel` is polled between reads; `timeout_secs` bounds the whole
/// generation. Returns the full text.
pub fn generate_stream_at<F: FnMut(&str)>(
    addr: &str,
    model: &str,
    prompt: &str,
    timeout_secs: u64,
    cancel: &AtomicBool,
    mut on_delta: F,
) -> Result<String> {
    let addr = normalize_addr(addr);
    let body = serde_json::json!({"model": model, "prompt": prompt, "stream": true}).to_string();
    let mut stream = TcpStream::connect_timeout(&addr.parse()?, Duration::from_secs(2))?;
    // Short read timeout so cancellation / overall deadline stay responsive.
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let req = format!(
        "POST /api/generate HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes())?;

    let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(1));
    let mut raw: Vec<u8> = Vec::new(); // until headers complete
    let mut headers_done = false;
    let mut chunked = false;
    let mut decoder = ChunkedDecoder::new();
    let mut pending = String::new(); // decoded payload awaiting a full line
    let mut full = String::new();
    let mut buf = [0u8; 8192];

    let handle_payload = |payload: &[u8],
                              pending: &mut String,
                              full: &mut String,
                              on_delta: &mut F|
     -> Result<bool> {
        pending.push_str(&String::from_utf8_lossy(payload));
        let mut done = false;
        while let Some(nl) = pending.find('\n') {
            let line: String = pending.drain(..=nl).collect();
            let (delta, d) = parse_stream_line(&line)?;
            if !delta.is_empty() {
                full.push_str(&delta);
                on_delta(&delta);
            }
            done |= d;
        }
        Ok(done)
    };

    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("{CANCELLED_MSG}");
        }
        if Instant::now() > deadline {
            bail!("生成超时（>{} 秒），已中止", timeout_secs.max(1));
        }
        match stream.read(&mut buf) {
            Ok(0) => break, // server closed
            Ok(n) => {
                let data = &buf[..n];
                if !headers_done {
                    raw.extend_from_slice(data);
                    let Some(pos) = find_subslice(&raw, b"\r\n\r\n") else {
                        continue;
                    };
                    let head = String::from_utf8_lossy(&raw[..pos]).to_string();
                    if !head.contains(" 200") {
                        bail!(
                            "Ollama HTTP 错误: {}",
                            head.lines().next().unwrap_or("")
                        );
                    }
                    chunked = head.to_lowercase().contains("transfer-encoding: chunked");
                    headers_done = true;
                    let rest: Vec<u8> = raw[pos + 4..].to_vec();
                    raw.clear();
                    if !rest.is_empty() {
                        let payload = if chunked { decoder.feed(&rest) } else { rest };
                        if handle_payload(&payload, &mut pending, &mut full, &mut on_delta)? {
                            break;
                        }
                    }
                } else {
                    let payload = if chunked {
                        decoder.feed(data)
                    } else {
                        data.to_vec()
                    };
                    if handle_payload(&payload, &mut pending, &mut full, &mut on_delta)? {
                        break;
                    }
                    if chunked && decoder.is_finished() {
                        break;
                    }
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue; // poll cancel / deadline again
            }
            Err(e) => return Err(e.into()),
        }
    }
    // Flush a trailing line without newline.
    if !pending.trim().is_empty() {
        let (delta, _) = parse_stream_line(&pending)?;
        if !delta.is_empty() {
            full.push_str(&delta);
            on_delta(&delta);
        }
    }
    if full.trim().is_empty() {
        bail!("模型返回为空");
    }
    Ok(full.trim().to_string())
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Arc;

    #[test]
    fn parse_embedding_shapes() {
        assert_eq!(parse_embedding(r#"{"embedding":[0.1,-0.2,3]}"#).unwrap().len(), 3);
        assert_eq!(parse_embedding(r#"{"embeddings":[[1,2]]}"#).unwrap(), vec![1.0, 2.0]);
        assert!(parse_embedding(r#"{"error":"model not found"}"#).is_err());
        assert_eq!(normalize_addr("http://localhost:11434/"), "localhost:11434");
        assert_eq!(normalize_addr(""), OLLAMA_ADDR);
        assert_eq!(
            parse_tags(r#"{"models":[{"name":"qwen3:4b"},{"name":"bge-m3"}]}"#),
            vec!["qwen3:4b".to_string(), "bge-m3".to_string()]
        );
        assert!(parse_tags("not json").is_empty());
    }

    #[test]
    fn degraded_mode_classification() {
        assert_eq!(ai_mode(&OllamaStatus::NotChecked, ""), AiMode::LocalRules);
        assert_eq!(
            ai_mode(&OllamaStatus::NotConnected("x".into()), ""),
            AiMode::LocalRules
        );
        assert_eq!(
            ai_mode(&OllamaStatus::Connected { models: vec![] }, ""),
            AiMode::ConnectedNoModel
        );
        let ready = ai_mode(
            &OllamaStatus::Connected {
                models: vec!["a".into(), "b".into()],
            },
            "b",
        );
        assert_eq!(ready, AiMode::Ready { model: "b".into() });
        assert!(AiMode::LocalRules.label().contains("本地规则模式"));
        assert!(enable_ai_steps("127.0.0.1:11434", "bge-m3").contains("ollama pull bge-m3"));
        assert!(should_fallback_to_non_stream(false, false));
        assert!(!should_fallback_to_non_stream(true, false));
        assert!(!should_fallback_to_non_stream(false, true));
    }

    #[test]
    fn stream_line_and_chunked_decoder() {
        assert_eq!(
            parse_stream_line(r#"{"response":"雾","done":false}"#).unwrap(),
            ("雾".to_string(), false)
        );
        assert_eq!(
            parse_stream_line(r#"{"response":"","done":true}"#).unwrap(),
            (String::new(), true)
        );
        assert!(parse_stream_line(r#"{"error":"model not found"}"#).is_err());
        // chunked payload split at awkward byte boundaries
        let payload = "{\"response\":\"雾港\"}\n{\"response\":\"来信\"}\n";
        let wire = format!("{:x}\r\n{}\r\n0\r\n\r\n", payload.len(), payload);
        let mut dec = ChunkedDecoder::new();
        let mut out = Vec::new();
        for piece in wire.as_bytes().chunks(3) {
            out.extend(dec.feed(piece));
        }
        assert_eq!(String::from_utf8(out).unwrap(), payload);
        assert!(dec.is_finished());
    }

    /// Local mock Ollama on 127.0.0.1 (ephemeral port): serves
    /// /api/tags, /api/embeddings and /api/generate (stream NDJSON
    /// over chunked HTTP, or plain JSON). Records request bodies.
    /// This tests our client against the wire protocol — it is NOT a
    /// real Ollama/bge-m3 measurement.
    struct MockOllama {
        addr: String,
        requests: Arc<std::sync::Mutex<Vec<String>>>,
    }

    fn mock_ollama(stream_delay_ms: u64) -> MockOllama {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
        let req2 = requests.clone();
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut sock) = conn else { break };
                let req3 = req2.clone();
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(sock.try_clone().unwrap());
                    let mut request_line = String::new();
                    let _ = reader.read_line(&mut request_line);
                    let mut content_len = 0usize;
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0
                            || line == "\r\n"
                            || line == "\n"
                        {
                            break;
                        }
                        if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                            content_len = v.trim().parse().unwrap_or(0);
                        }
                    }
                    let mut body = vec![0u8; content_len];
                    let _ = reader.read_exact(&mut body);
                    let body = String::from_utf8_lossy(&body).to_string();
                    req3.lock().unwrap().push(format!("{request_line}{body}"));
                    if request_line.contains("/api/tags") {
                        let payload = r#"{"models":[{"name":"qwen3:4b"},{"name":"bge-m3"}]}"#;
                        let _ = write!(
                            sock,
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            payload.len(),
                            payload
                        );
                    } else if request_line.contains("/api/embeddings") {
                        let payload = r#"{"embedding":[0.25,-0.5,1.0]}"#;
                        let _ = write!(
                            sock,
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            payload.len(),
                            payload
                        );
                    } else if body.contains("\"stream\":true") {
                        let _ = write!(
                            sock,
                            "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
                        );
                        for piece in ["雾", "港", "来信"] {
                            let line = format!(
                                "{{\"response\":\"{piece}\",\"done\":false}}\n"
                            );
                            let _ = write!(sock, "{:x}\r\n{}\r\n", line.len(), line);
                            let _ = sock.flush();
                            if stream_delay_ms > 0 {
                                std::thread::sleep(Duration::from_millis(stream_delay_ms));
                            }
                        }
                        let last = "{\"response\":\"\",\"done\":true}\n";
                        let _ = write!(sock, "{:x}\r\n{}\r\n0\r\n\r\n", last.len(), last);
                    } else {
                        let payload = r#"{"response":"非流式结果","done":true}"#;
                        let _ = write!(
                            sock,
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            payload.len(),
                            payload
                        );
                    }
                    let _ = sock.flush();
                });
            }
        });
        MockOllama { addr, requests }
    }

    #[test]
    fn mock_ollama_tags_embeddings_and_non_stream() {
        let mock = mock_ollama(0);
        assert_eq!(
            list_models_at(&mock.addr).unwrap(),
            vec!["qwen3:4b".to_string(), "bge-m3".to_string()]
        );
        match check_ollama_at(&mock.addr) {
            OllamaStatus::Connected { models } => assert_eq!(models.len(), 2),
            other => panic!("expected Connected, got {other:?}"),
        }
        assert_eq!(
            embed_at_timeout(&mock.addr, "bge-m3", "雾港", 5).unwrap(),
            vec![0.25, -0.5, 1.0]
        );
        assert_eq!(
            generate_at_timeout(&mock.addr, "qwen3:4b", "写一句", 5).unwrap(),
            "非流式结果"
        );
        let reqs = mock.requests.lock().unwrap().join("\n");
        assert!(reqs.contains("/api/tags"), "{reqs}");
        assert!(reqs.contains("\"stream\":false"), "{reqs}");
    }

    #[test]
    fn mock_ollama_streaming_deltas_and_cancel() {
        // fast stream: deltas arrive incrementally, full text assembled
        let mock = mock_ollama(0);
        let cancel = AtomicBool::new(false);
        let mut deltas: Vec<String> = Vec::new();
        let full = generate_stream_at(&mock.addr, "qwen3:4b", "写", 10, &cancel, |d| {
            deltas.push(d.to_string())
        })
        .unwrap();
        assert_eq!(full, "雾港来信");
        assert_eq!(deltas, vec!["雾", "港", "来信"]);
        assert!(mock
            .requests
            .lock()
            .unwrap()
            .join("\n")
            .contains("\"stream\":true"));

        // slow stream + cancel flag set from another thread mid-flight
        let slow = mock_ollama(400);
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel2 = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            cancel2.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let err = generate_stream_at(&slow.addr, "qwen3:4b", "写", 30, &cancel, |_| {})
            .unwrap_err();
        assert!(format!("{err}").contains("已取消"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(5), "cancel must be prompt");
    }
}
