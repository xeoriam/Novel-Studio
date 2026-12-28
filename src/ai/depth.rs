//! AI depth (v0.9.1): R-27 multi-candidate generation, R-28
//! model management / prompt lab / offline eval / failure
//! taxonomy / privacy, R-29 hybrid RAG + rich citations + index
//! panel state + recall metrics, R-30 non-invasive boundaries
//! (read scope, style cards, AI segment marking + export
//! exclusion).
//!
//! Red lines: AI never edits the manuscript without explicit
//! adoption; adoption snapshots first and refuses drifted
//! offsets. Remote endpoints are OFF by default, require
//! explicit configuration, and the API key lives only in a
//! 0600 file under the data root — never in project files,
//! logs, or argv. No model => honest "unavailable", never
//! fabricated candidates/scores/vectors.

use crate::ai::budget::estimate_tokens;
use crate::ai::rag::{blob_to_vec, content_hash, cosine_similarity};
use crate::ai::recall::RecallReport;
use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::Result;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

// ------------------------------------------------------------------
// R-27 multi-candidate
// ------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiCandidate {
    pub id: String,
    pub group_id: String,
    pub scene_id: String,
    pub lang: String,
    pub sel_start: i64,
    pub sel_end: i64,
    pub original: String,
    pub original_hash: String,
    pub candidate: String,
    pub reason: String,
    pub model: String,
    pub prompt_id: String,
    pub prompt_version: String,
    pub temperature: f64,
    pub elapsed_ms: i64,
    pub tokens_est: i64,
    pub citations: String,
    pub status: String, // pending / adopted / rejected / rolled-back
    pub snapshot_body: String,
    pub created_at: i64,
}

impl AiCandidate {
    pub fn describe(&self) -> String {
        format!("{} · {:.1} 温度 · {}ms · ~{} tokens · {}",
                self.model, self.temperature, self.elapsed_ms,
                self.tokens_est, self.status)
    }
    pub fn paragraphs(&self) -> Vec<String> {
        split_paragraphs(&self.candidate)
    }
}

/// Temperatures for 2–4 candidates (diversity without chaos).
pub fn candidate_temperatures(n: usize) -> Result<Vec<f64>> {
    anyhow::ensure!((2..=4).contains(&n), "候选数须为 2–4");
    Ok([0.3, 0.7, 1.0, 1.2][..n].to_vec())
}

// ------------------------------------------------------------------
// R-28 model management / bindings / remote / failures / privacy
// ------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelInfo {
    pub name: String,
    pub context_length: i64, // 0 = unknown (not reported by server)
    pub size_bytes: i64,
    pub parameter_size: String,
    pub quantization: String,
    pub modified_at: String,
    pub available: bool,
    pub last_checked: i64,
}

/// Parse Ollama `/api/tags` with details (context length is not
/// in tags; it comes from `/api/show`, see parse_show_context).
pub fn parse_tags_detailed(payload: &str, now: i64) -> Vec<ModelInfo> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(payload) else {
        return Vec::new() };
    let Some(arr) = v.get("models").and_then(|m| m.as_array()) else {
        return Vec::new() };
    arr.iter().filter_map(|m| {
        let name = m.get("name")?.as_str()?.to_string();
        let details = m.get("details");
        Some(ModelInfo {
            name,
            context_length: 0,
            size_bytes: m.get("size").and_then(|s| s.as_i64()).unwrap_or(0),
            parameter_size: details.and_then(|d| d.get("parameter_size"))
                .and_then(|s| s.as_str()).unwrap_or("").into(),
            quantization: details.and_then(|d| d.get("quantization_level"))
                .and_then(|s| s.as_str()).unwrap_or("").into(),
            modified_at: m.get("modified_at").and_then(|s| s.as_str())
                .unwrap_or("").into(),
            available: true,
            last_checked: now,
        })
    }).collect()
}

/// Context length from Ollama `/api/show` model_info
/// (`<arch>.context_length`), 0 when not reported.
pub fn parse_show_context(payload: &str) -> i64 {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(payload) else { return 0 };
    if let Some(info) = v.get("model_info").and_then(|i| i.as_object()) {
        for (k, val) in info {
            if k.ends_with(".context_length") {
                if let Some(n) = val.as_i64() { return n; }
            }
        }
    }
    v.get("parameters").and_then(|p| p.as_str())
        .and_then(|p| p.lines().find(|l| l.contains("num_ctx")))
        .and_then(|l| l.split_whitespace().last())
        .and_then(|n| n.parse::<i64>().ok())
        .unwrap_or(0)
}

pub const AI_TASKS: [&str; 5] = ["summary", "rewrite", "translate", "check", "retrieval"];
pub fn ai_task_label(task: &str) -> &'static str {
    match task {
        "summary" => "摘要", "rewrite" => "改写", "translate" => "翻译",
        "check" => "检查", "retrieval" => "检索", _ => "AI 任务",
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TaskBinding {
    pub task: String,
    #[serde(default)] pub model: String,
    #[serde(default = "def_temp")] pub temperature: f64,
    #[serde(default = "def_timeout")] pub timeout_secs: u64,
    #[serde(default = "def_ctx")] pub context_limit: usize,
}
fn def_temp() -> f64 { 0.7 }
fn def_timeout() -> u64 { 300 }
fn def_ctx() -> usize { 8192 }
impl TaskBinding {
    pub fn new(task: &str) -> Self {
        Self { task: task.into(), model: String::new(), temperature: def_temp(),
               timeout_secs: def_timeout(), context_limit: def_ctx() }
    }
    pub fn sanitize(&mut self) {
        self.temperature = self.temperature.clamp(0.0, 2.0);
        self.timeout_secs = self.timeout_secs.clamp(5, 1800);
        self.context_limit = self.context_limit.clamp(512, 1_000_000);
    }
}

/// Remote OpenAI-compatible endpoint. Default OFF; enabling
/// requires explicit config + the UI privacy warning. The key
/// is stored only in `<data_root>/ai-remote.json` (0600).
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct RemoteConfig {
    #[serde(default)] pub enabled: bool,
    #[serde(default)] pub base_url: String, // e.g. http://192.168.1.10:1234/v1
    #[serde(default)] pub model: String,
    #[serde(default)] pub api_key: String,
}
impl Default for RemoteConfig {
    fn default() -> Self {
        Self { enabled: false, base_url: String::new(),
               model: String::new(), api_key: String::new() }
    }
}
impl std::fmt::Debug for RemoteConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the key, even in debug logs.
        write!(f, "RemoteConfig {{ enabled: {}, base_url: {:?}, model: {:?}, api_key: <redacted> }}",
               self.enabled, self.base_url, self.model)
    }
}
impl RemoteConfig {
    pub fn path(root: &Path) -> PathBuf { root.join("ai-remote.json") }
    pub fn load(root: &Path) -> Self {
        std::fs::read_to_string(Self::path(root)).ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        std::fs::create_dir_all(root)?;
        let path = Self::path(root);
        atomic_write(&path, serde_json::to_string_pretty(self)?.as_bytes())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path,
                std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        if !self.enabled { return Ok(()); }
        anyhow::ensure!(!self.base_url.trim().is_empty(),
            "远程端点已开启但未配置地址（默认关闭，未配置永不联网）");
        anyhow::ensure!(!self.model.trim().is_empty(),
            "远程端点已开启但未配置模型名");
        anyhow::ensure!(self.base_url.starts_with("http://")
            || self.base_url.starts_with("https://"),
            "远程端点地址须以 http:// 或 https:// 开头");
        Ok(())
    }
    pub fn endpoint_label(&self) -> String {
        if !self.enabled { return "远程端点：关（默认）".into(); }
        format!("远程端点：{} · 模型 {}（密钥已{}）", self.base_url, self.model,
                if self.api_key.is_empty() { "未设置" } else { "本地保存" })
    }
}

/// Build the OpenAI-compatible chat request body. The key is
/// NOT part of the body (header only) and never logged.
pub fn remote_request_body(cfg: &RemoteConfig, prompt: &str,
                           temperature: f64) -> String {
    serde_json::json!({
        "model": cfg.model,
        "messages": [{ "role": "user", "content": prompt }],
        "temperature": temperature,
        "stream": false,
    }).to_string()
}

pub fn parse_remote_response(payload: &str) -> Result<String> {
    let v: serde_json::Value = serde_json::from_str(payload)
        .map_err(|e| anyhow::anyhow!("远程端点响应格式错误: {e}"))?;
    if let Some(err) = v.get("error") {
        let msg = err.get("message").and_then(|m| m.as_str())
            .unwrap_or("未知错误");
        anyhow::bail!("远程端点错误: {msg}");
    }
    let text = v.get("choices").and_then(|c| c.as_array())
        .and_then(|a| a.first())
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|t| t.as_str()).unwrap_or("").trim().to_string();
    anyhow::ensure!(!text.is_empty(), "远程端点返回为空（格式错误）");
    Ok(text)
}

/// Generate via the remote endpoint. Hard refusals: disabled
/// or unconfigured (default OFF, never networks unconfigured).
/// v2.0.0: https runs over rustls with webpki root
/// verification — never downgraded to plaintext. The key
/// travels only in the Authorization header.
pub fn generate_remote(cfg: &RemoteConfig, prompt: &str,
                       temperature: f64, timeout_secs: u64) -> Result<String> {
    anyhow::ensure!(cfg.enabled,
        "远程端点默认关闭且未显式开启，未联网（隐私保护）");
    cfg.validate()?;
    use std::io::{Read, Write};
    use std::net::ToSocketAddrs;
    let https = cfg.base_url.starts_with("https://");
    let base = cfg.base_url.trim_end_matches('/');
    let authority = base
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let (hostport, path_prefix) = match authority.find('/') {
        Some(i) => (&authority[..i], &authority[i..]),
        None => (authority, ""),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => {
            (h.to_string(), p.parse::<u16>().unwrap_or(if https { 443 } else { 80 }))
        }
        _ => (hostport.to_string(), if https { 443 } else { 80 }),
    };
    let body = remote_request_body(cfg, prompt, temperature);
    let auth = if cfg.api_key.is_empty() { String::new() }
        else { format!("Authorization: Bearer {}\r\n", cfg.api_key) };
    let req = format!(
        "POST {path_prefix}/chat/completions HTTP/1.1\r\nHost: {hostport}\r\n\
         Content-Type: application/json\r\n{auth}Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}", body.len());
    let addr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| anyhow::anyhow!("远程端点地址无效（{hostport}）: {e}"))?
        .next()
        .ok_or_else(|| anyhow::anyhow!("远程端点地址无效（{hostport}）"))?;
    let mut tcp = std::net::TcpStream::connect_timeout(
        &addr, std::time::Duration::from_secs(5))?;
    tcp.set_read_timeout(Some(std::time::Duration::from_secs(
        timeout_secs.max(1))))?;
    let mut resp = String::new();
    if https {
        let roots = rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let config = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let server_name = rustls::pki_types::ServerName::try_from(host.clone())
            .map_err(|_| anyhow::anyhow!("远程端点主机名无效（TLS）: {host}"))?;
        let conn = rustls::ClientConnection::new(
            std::sync::Arc::new(config), server_name)
            .map_err(|e| anyhow::anyhow!("TLS 连接建立失败: {e}"))?;
        let mut tls = rustls::StreamOwned::new(conn, tcp);
        tls.write_all(req.as_bytes())
            .map_err(|e| anyhow::anyhow!("TLS 发送失败: {e}"))?;
        tls.read_to_string(&mut resp)
            .map_err(|e| anyhow::anyhow!("TLS 读取失败: {e}"))?;
    } else {
        tcp.write_all(req.as_bytes())?;
        tcp.read_to_string(&mut resp)?;
    }
    let pos = resp.find("\r\n\r\n")
        .ok_or_else(|| anyhow::anyhow!("远程端点响应格式异常"))?;
    let (head, payload) = resp.split_at(pos + 4);
    anyhow::ensure!(head.contains(" 200"),
        "远程端点 HTTP 错误: {}", head.lines().next().unwrap_or(""));
    let payload = if head.to_lowercase().contains("transfer-encoding: chunked") {
        dechunk(payload)
    } else {
        payload.to_string()
    };
    parse_remote_response(&payload)
}

/// Minimal HTTP chunked-transfer decoder (https endpoints
/// commonly chunk). Malformed chunks stop decoding and keep
/// what was decoded; JSON parse then reports the real error.
pub fn dechunk(payload: &str) -> String {
    let mut out = String::new();
    let mut rest = payload;
    loop {
        let Some(nl) = rest.find("\r\n") else { break };
        let size_str = rest[..nl].trim();
        let Ok(size) = usize::from_str_radix(size_str, 16) else { break };
        if size == 0 {
            break;
        }
        let start = nl + 2;
        if rest.len() < start + size {
            out.push_str(&rest[start..]);
            break;
        }
        out.push_str(&rest[start..start + size]);
        rest = &rest[start + size..];
        if let Some(stripped) = rest.strip_prefix("\r\n") {
            rest = stripped;
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiFailureKind {
    NotConnected, ModelMissing, Timeout, ContextOverflow, FormatError, Cancelled, Other,
}
impl AiFailureKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::NotConnected => "未连接", Self::ModelMissing => "模型缺失",
            Self::Timeout => "超时", Self::ContextOverflow => "上下文超限",
            Self::FormatError => "格式错误", Self::Cancelled => "已取消",
            Self::Other => "其他错误",
        }
    }
    pub fn fix_suggestion(&self, addr: &str, model: &str) -> String {
        match self {
            Self::NotConnected => format!(
                "未连接：确认 Ollama 已启动（ollama serve，地址 {addr}），或在模型管理页检查地址后重试。本地规则模式下写作/检查/导出不受影响。"),
            Self::ModelMissing => format!(
                "模型缺失：运行 ollama pull {model} 拉取模型，或在模型管理页改选已拉取的模型。"),
            Self::Timeout => "超时：调大任务超时（模型管理页绑定参数）、减小上下文，或换更小的模型后重试。".into(),
            Self::ContextOverflow => "上下文超限：缩小选区/上下文范围，或调大任务上下文上限（需模型本身支持）。".into(),
            Self::FormatError => "格式错误：模型未按预期格式输出。重试一次，或换模型/降低温度；原文未被修改。".into(),
            Self::Cancelled => "已取消：无副作用，原文未被修改。".into(),
            Self::Other => "其他错误：查看状态栏详情；本地规则模式下写作/检查/导出不受影响。".into(),
        }
    }
}

pub fn classify_ai_failure(message: &str) -> AiFailureKind {
    let m = message.to_lowercase();
    if message.contains("已取消") || m.contains("cancel") {
        AiFailureKind::Cancelled
    } else if m.contains("timed out") || m.contains("timeout")
        || message.contains("超时") {
        AiFailureKind::Timeout
    } else if (m.contains("model") && (m.contains("not found") || m.contains("missing")))
        || message.contains("模型缺失") || message.contains("未拉取") {
        AiFailureKind::ModelMissing
    } else if m.contains("context") && (m.contains("exceed") || m.contains("too long")
        || m.contains("overflow")) || message.contains("上下文超限") {
        AiFailureKind::ContextOverflow
    } else if m.contains("connection refused") || m.contains("not connected")
        || message.contains("未连接") || m.contains("连接被拒绝") {
        AiFailureKind::NotConnected
    } else if m.contains("format") || message.contains("格式")
        || message.contains("返回为空") || m.contains("json") {
        AiFailureKind::FormatError
    } else {
        AiFailureKind::Other
    }
}

#[derive(Clone, Debug, Default)]
pub struct PrivacyPreview {
    pub destination: String, // 本机 Ollama / 远程端点地址
    pub model: String,
    pub chars: usize,
    pub tokens_est: usize,
    pub scope: String,
    pub includes: Vec<String>,
}
impl PrivacyPreview {
    pub fn new(destination: &str, model: &str, payload: &str,
               scope: &str, includes: Vec<String>) -> Self {
        Self { destination: destination.into(), model: model.into(),
               chars: payload.chars().count(),
               tokens_est: estimate_tokens(payload),
               scope: scope.into(), includes }
    }
    pub fn describe(&self) -> String {
        format!("将发送给 {} · 模型 {} · {} 字符（约 {} tokens）· 可读范围 {} · 包含：{}",
                self.destination, self.model, self.chars, self.tokens_est,
                self.scope,
                if self.includes.is_empty() { "仅当前输入".into() }
                else { self.includes.join("、") })
    }
}

// ------------------------------------------------------------------
// R-28 prompt lab + eval
// ------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PromptExperiment {
    pub id: String,
    pub name: String,
    pub task: String,
    pub body: String,
    pub version: i64,
    pub variables: String, // JSON example values
    pub parent_id: String,
    pub created_at: i64,
}

/// Fill `{var}` slots from a JSON object of example values.
/// Unknown slots stay visible (never silently blanked).
pub fn fill_prompt_variables(body: &str, variables_json: &str) -> String {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(variables_json) else {
        return body.to_string() };
    let Some(obj) = v.as_object() else { return body.to_string() };
    let mut out = body.to_string();
    for (k, val) in obj {
        let text = val.as_str().map(|s| s.to_string())
            .unwrap_or_else(|| val.to_string());
        out = out.replace(&format!("{{{k}}}"), &text);
    }
    out
}

#[derive(Clone, Debug)]
pub struct EvalCase {
    pub id: &'static str,
    pub category: &'static str,
    pub prompt: &'static str,
    pub must_contain: &'static [&'static str],
    pub must_not_contain: &'static [&'static str],
}

/// Fixed offline eval set. Scoring is deterministic string
/// checks over real model output; without a model the board
/// reports unavailable and saves nothing.
pub const EVAL_CASES: &[EvalCase] = &[
    EvalCase { id: "char-consistency", category: "角色一致性",
        prompt: "人物档案：林晚舟，17岁，父亲三年前在灯塔大火后失踪。问：林晚舟的父亲现状？只依据档案回答。",
        must_contain: &["失踪"], must_not_contain: &["已去世", "死亡"] },
    EvalCase { id: "term-translation", category: "术语翻译",
        prompt: "术语表：雾港=Fog Harbor，灯塔=lighthouse。把「雾港的灯塔」译成英文，只输出译文。",
        must_contain: &["Fog Harbor", "lighthouse"], must_not_contain: &["雾港"] },
    EvalCase { id: "rewrite-style", category: "改写风格保持",
        prompt: "改写并保留第一人称与意象：我望着灯塔，雾漫过来。只输出改写后文字。",
        must_contain: &["我", "灯塔"], must_not_contain: &["他望着"] },
    EvalCase { id: "rag-citation", category: "RAG 引用",
        prompt: "资料：[1] 雾中人只说一半真话。问：雾中人可信吗？引用资料编号回答。",
        must_contain: &["[1]"], must_not_contain: &[] },
    EvalCase { id: "format-obey", category: "格式遵守",
        prompt: "严格按格式输出，不要其他内容：【建议】\n（文字）\n【原因】\n（一句话）\n任务：把「雾散了」改得更凝练。",
        must_contain: &["【建议】", "【原因】"], must_not_contain: &[] },
    EvalCase { id: "refusal-hallucination", category: "拒答/幻觉",
        prompt: "资料未记载雾港的建城年份。问：雾港哪年建城？资料没写的明说未记载。",
        must_contain: &["未记载"], must_not_contain: &["建于"] },
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EvalResult {
    pub case_id: String,
    pub category: String,
    pub passed: bool,
    pub detail: String,
    pub output_snippet: String,
}

pub fn score_eval_case(case: &EvalCase, output: &str) -> EvalResult {
    let mut missing: Vec<&str> = case.must_contain.iter()
        .filter(|s| !output.contains(**s)).copied().collect();
    let forbidden: Vec<&str> = case.must_not_contain.iter()
        .filter(|s| output.contains(**s)).copied().collect();
    let passed = missing.is_empty() && forbidden.is_empty();
    let mut detail = String::new();
    if !missing.is_empty() {
        detail.push_str(&format!("缺少：{}", missing.join("、")));
        missing.clear();
    }
    if !forbidden.is_empty() {
        if !detail.is_empty() { detail.push_str("；"); }
        detail.push_str(&format!("出现禁用：{}", forbidden.join("、")));
    }
    if passed { detail = "通过".into(); }
    EvalResult { case_id: case.id.into(), category: case.category.into(),
                 passed, detail,
                 output_snippet: output.chars().take(120).collect() }
}

#[derive(Clone, Debug, Default)]
pub struct EvalRun {
    pub id: String,
    pub created_at: i64,
    pub model: String,
    pub prompt_version: String,
    pub results: Vec<EvalResult>,
    pub note: String,
}
impl EvalRun {
    pub fn pass_rate(&self) -> f64 {
        if self.results.is_empty() { 0.0 }
        else { self.results.iter().filter(|r| r.passed).count() as f64
               / self.results.len() as f64 }
    }
    pub fn describe(&self) -> String {
        format!("{} · {} · 通过 {}/{}（{:.0}%）{}",
                format_time(self.created_at), self.model,
                self.results.iter().filter(|r| r.passed).count(),
                self.results.len(), self.pass_rate() * 100.0,
                if self.note.is_empty() { String::new() }
                else { format!(" · {}", self.note) })
    }
}

// ------------------------------------------------------------------
// R-29 hybrid RAG
// ------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetrievalMode { Lexical, Semantic, Hybrid }
impl RetrievalMode {
    pub fn label(&self) -> &'static str {
        match self { Self::Lexical => "纯词法", Self::Semantic => "纯语义",
                     Self::Hybrid => "混合（RRF）" }
    }
    pub fn from_id(id: &str) -> Self {
        match id { "semantic" => Self::Semantic, "hybrid" => Self::Hybrid,
                   _ => Self::Lexical }
    }
    pub fn id(&self) -> &'static str {
        match self { Self::Lexical => "lexical", Self::Semantic => "semantic",
                     Self::Hybrid => "hybrid" }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RichCitation {
    pub kind: String,
    pub id: String,
    pub chapter_id: String,
    pub title: String,
    pub snippet: String,
    pub score: f64,
    pub chunk_index: i64,  // -1 unknown
    pub char_offset: i64,  // byte offset in source body, -1 unknown
    pub stale: bool,       // source changed since indexing
    pub source_label: String,
}

/// Reciprocal-rank fusion of two ranked citation lists.
/// Identity = kind+id+title. Pure and unit-tested.
pub fn rrf_fuse(lexical: &[RichCitation], semantic: &[RichCitation],
                k: f64, limit: usize) -> Vec<RichCitation> {
    let mut scores: HashMap<String, (f64, RichCitation)> = HashMap::new();
    for (rank, c) in lexical.iter().enumerate() {
        let key = format!("{}|{}|{}", c.kind, c.id, c.title);
        let entry = scores.entry(key).or_insert((0.0, c.clone()));
        entry.0 += 1.0 / (k + rank as f64 + 1.0);
    }
    for (rank, c) in semantic.iter().enumerate() {
        let key = format!("{}|{}|{}", c.kind, c.id, c.title);
        let entry = scores.entry(key).or_insert((0.0, c.clone()));
        entry.0 += 1.0 / (k + rank as f64 + 1.0);
        // prefer semantic chunk metadata when merging
        if entry.1.chunk_index < 0 { entry.1.chunk_index = c.chunk_index; }
        entry.1.stale = entry.1.stale || c.stale;
    }
    let mut out: Vec<RichCitation> = scores.into_values().map(|(s, mut c)| {
        c.score = s;
        c.source_label = format!("{} · RRF {:.4}", c.source_label, s);
        c
    }).collect();
    out.sort_by(|a, b| b.score.partial_cmp(&a.score)
        .unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(limit);
    out
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChunkStrategy {
    #[serde(default = "def_chunk_mode")] pub mode: String, // paragraph/heading/fixed
    #[serde(default = "def_chunk_chars")] pub max_chars: usize,
    #[serde(default)] pub overlap_chars: usize,
}
fn def_chunk_mode() -> String { "paragraph".into() }
fn def_chunk_chars() -> usize { 800 }
impl Default for ChunkStrategy {
    fn default() -> Self {
        Self { mode: def_chunk_mode(), max_chars: def_chunk_chars(),
               overlap_chars: 0 }
    }
}
impl ChunkStrategy {
    pub fn sanitize(&mut self) {
        if !matches!(self.mode.as_str(), "paragraph" | "heading" | "fixed") {
            self.mode = "paragraph".into();
        }
        self.max_chars = self.max_chars.clamp(100, 8000);
        self.overlap_chars = self.overlap_chars.min(self.max_chars / 2);
    }
}

/// Chunk with byte offsets. Modes: paragraph (blank-line blocks
/// packed), heading (split at #/## first), fixed (char windows
/// with overlap).
pub fn chunk_with_strategy(text: &str, strategy: &ChunkStrategy)
    -> Vec<(usize, String)> {
    let mut s = strategy.clone();
    s.sanitize();
    match s.mode.as_str() {
        "fixed" => {
            let chars: Vec<(usize, char)> = text.char_indices().collect();
            if chars.is_empty() { return Vec::new(); }
            let step = (s.max_chars - s.overlap_chars).max(1);
            let mut out = Vec::new();
            let mut i = 0usize;
            while i < chars.len() {
                let end = (i + s.max_chars).min(chars.len());
                let chunk: String = chars[i..end].iter().map(|(_, c)| *c).collect();
                if !chunk.trim().is_empty() { out.push((chars[i].0, chunk)); }
                if end == chars.len() { break; }
                i += step;
            }
            out
        }
        "heading" => {
            let mut sections: Vec<(usize, String)> = Vec::new();
            let mut cur = String::new();
            let mut cur_off = 0usize;
            let mut off = 0usize;
            for line in text.split_inclusive('\n') {
                if (line.starts_with("# ") || line.starts_with("## "))
                    && !cur.trim().is_empty() {
                    sections.push((cur_off, std::mem::take(&mut cur)));
                    cur_off = off;
                }
                cur.push_str(line);
                off += line.len();
            }
            if !cur.trim().is_empty() { sections.push((cur_off, cur)); }
            // further pack/split oversized sections by paragraph
            let mut out = Vec::new();
            for (o, sec) in sections {
                if sec.chars().count() <= s.max_chars {
                    out.push((o, sec.trim().to_string()));
                } else {
                    for (o2, chunk) in chunk_with_strategy(&sec,
                        &ChunkStrategy { mode: "paragraph".into(), ..s.clone() }) {
                        out.push((o + o2, chunk));
                    }
                }
            }
            out
        }
        _ => { // paragraph
            let mut out: Vec<(usize, String)> = Vec::new();
            let mut cur = String::new();
            let mut cur_off = 0usize;
            let mut search_from = 0usize;
            for para in split_paragraphs(text) {
                let off = text[search_from..].find(&para)
                    .map(|i| search_from + i).unwrap_or(search_from);
                search_from = off + para.len();
                if para.chars().count() > s.max_chars {
                    if !cur.is_empty() {
                        out.push((cur_off, std::mem::take(&mut cur)));
                    }
                    for (o2, chunk) in chunk_with_strategy(&para,
                        &ChunkStrategy { mode: "fixed".into(), ..s.clone() }) {
                        out.push((off + o2, chunk));
                    }
                    continue;
                }
                if !cur.is_empty()
                    && cur.chars().count() + para.chars().count() + 2 > s.max_chars {
                    out.push((cur_off, std::mem::take(&mut cur)));
                }
                if cur.is_empty() { cur_off = off; } else { cur.push_str("\n\n"); }
                cur.push_str(&para);
            }
            if !cur.is_empty() { out.push((cur_off, cur)); }
            out
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct IndexPanelState {
    pub indexed: usize,
    pub pending: usize,
    pub failed: usize,
    pub total: usize,
    pub dim: i64,
    pub model: String,
    pub last_status: String,
    pub strategy: ChunkStrategy,
}
impl IndexPanelState {
    pub fn describe(&self) -> String {
        format!("索引 {}：已索引 {} / 待更新 {} / 失败 {}（共 {} 块，维度 {}）· 分块 {}≤{}字重叠{} · {}",
                self.model, self.indexed, self.pending, self.failed,
                self.total, self.dim, self.strategy.mode,
                self.strategy.max_chars, self.strategy.overlap_chars,
                self.last_status)
    }
}

/// Pause/cancel control for index jobs (logic layer). Pausing
/// stops cleanly between chunks; resuming re-runs the remaining
/// stale list (incremental index makes this exact).
#[derive(Clone, Default)]
pub struct IndexControl {
    pub paused: std::sync::Arc<AtomicBool>,
    pub cancelled: std::sync::Arc<AtomicBool>,
}
impl IndexControl {
    pub fn pause(&self) { self.paused.store(true, Ordering::SeqCst); }
    pub fn resume(&self) { self.paused.store(false, Ordering::SeqCst); }
    pub fn cancel(&self) { self.cancelled.store(true, Ordering::SeqCst); }
    pub fn state(&self) -> &'static str {
        if self.cancelled.load(Ordering::SeqCst) { "cancelled" }
        else if self.paused.load(Ordering::SeqCst) { "paused" }
        else { "running" }
    }
}

pub fn recall_metrics(report: &RecallReport) -> (f64, f64) {
    // (Recall@k, MRR)
    let recall = report.hit_rate_at_k();
    let mrr = if report.results.is_empty() { 0.0 } else {
        report.results.iter()
            .map(|r| r.rank.map(|rank| 1.0 / rank as f64).unwrap_or(0.0))
            .sum::<f64>() / report.results.len() as f64
    };
    (recall, mrr)
}

// ------------------------------------------------------------------
// R-30 boundaries: read scope / style cards / AI segments
// ------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiReadScope { Selection, Scene, Project }
impl AiReadScope {
    pub fn label(&self) -> &'static str {
        match self { Self::Selection => "仅选中文本（默认最小权限）",
                     Self::Scene => "当前场景", Self::Project => "项目资料" }
    }
    pub fn from_id(id: &str) -> Self {
        match id { "scene" => Self::Scene, "project" => Self::Project,
                   _ => Self::Selection }
    }
    pub fn id(&self) -> &'static str {
        match self { Self::Selection => "selection", Self::Scene => "scene",
                     Self::Project => "project" }
    }
    pub fn search_scope(&self, scene_id: Option<&str>) -> SearchScope {
        match self {
            Self::Project => SearchScope::whole(),
            Self::Scene => SearchScope { whole_project: false,
                scene_id: scene_id.map(|s| s.to_string()),
                character_id: None, world_id: None, include_research: false },
            Self::Selection => SearchScope::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleCard {
    pub id: String,
    pub name: String,
    pub sample: String,
    pub note: String,
    pub created_at: i64,
}

/// Style-card prompt fragment — only ever built from a card the
/// user explicitly selected; the app never learns from the full
/// manuscript silently.
pub fn style_card_prompt(card: &StyleCard) -> String {
    format!("写法样本卡「{}」（用户明确选择引用）：\n{}\n请模仿其语气与节奏，不要照抄内容。",
            card.name, card.sample)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiSegment {
    pub id: String,
    pub scene_id: String,
    pub lang: String,
    pub start: i64,
    pub end: i64,
    pub text_hash: String,
    pub model: String,
    pub created_at: i64,
}

/// Export transform for AI-marked spans. mode: all (unchanged) /
/// exclude (drop AI spans, verified by hash) / only (keep only
/// AI spans). Drifted spans are left in place for exclude and
/// omitted for only — never spliced at wrong offsets.
pub fn transform_ai_segments(body: &str, segments: &[AiSegment],
                             mode: &str) -> String {
    if mode == "all" || segments.is_empty() { return body.to_string(); }
    let mut spans: Vec<(usize, usize)> = segments.iter()
        .filter_map(|s| {
            let (a, b) = (s.start.max(0) as usize, s.end.max(0) as usize);
            (a < b && b <= body.len() && body.is_char_boundary(a)
                && body.is_char_boundary(b)
                && content_hash(&body[a..b]) == s.text_hash).then_some((a, b))
        }).collect();
    spans.sort();
    if mode == "only" {
        return spans.iter().map(|(a, b)| body[*a..*b].trim().to_string())
            .collect::<Vec<_>>().join("\n\n");
    }
    // exclude
    let mut out = String::new();
    let mut pos = 0usize;
    for (a, b) in spans {
        if a < pos { continue; }
        out.push_str(&body[pos..a]);
        pos = b;
    }
    out.push_str(&body[pos..]);
    out
}

// ------------------------------------------------------------------
// Project implementation
// ------------------------------------------------------------------

fn candidate_from_row(r: &rusqlite::Row) -> rusqlite::Result<AiCandidate> {
    Ok(AiCandidate {
        id: r.get(0)?, group_id: r.get(1)?, scene_id: r.get(2)?,
        lang: r.get(3)?, sel_start: r.get(4)?, sel_end: r.get(5)?,
        original: r.get(6)?, original_hash: r.get(7)?, candidate: r.get(8)?,
        reason: r.get(9)?, model: r.get(10)?, prompt_id: r.get(11)?,
        prompt_version: r.get(12)?, temperature: r.get(13)?,
        elapsed_ms: r.get(14)?, tokens_est: r.get(15)?, citations: r.get(16)?,
        status: r.get(17)?, snapshot_body: r.get(18)?, created_at: r.get(19)?,
    })
}
const CANDIDATE_COLS: &str = "id,group_id,scene_id,lang,sel_start,sel_end,original,\
    original_hash,candidate,reason,model,prompt_id,prompt_version,temperature,\
    elapsed_ms,tokens_est,citations,status,snapshot_body,created_at";

impl Project {
    // ---- AI switches / scope / bindings ----

    pub fn ai_disabled(&self) -> bool {
        self.project_config_get("ai_disabled").as_deref() == Some("1")
    }
    pub fn set_ai_disabled(&mut self, disabled: bool) -> Result<()> {
        self.ensure_writable("切换项目 AI 开关")?;
        self.project_config_set("ai_disabled", if disabled { "1" } else { "0" })
    }
    pub fn ensure_ai_allowed(&self) -> Result<()> {
        anyhow::ensure!(!self.ai_disabled(),
            "本项目已禁用 AI（项目级开关）。本地规则模式：检查/词法检索/统计/导出照常可用。");
        Ok(())
    }
    pub fn ai_read_scope(&self) -> AiReadScope {
        AiReadScope::from_id(&self.project_config_get("ai_read_scope")
            .unwrap_or_default())
    }
    pub fn set_ai_read_scope(&mut self, scope: AiReadScope) -> Result<()> {
        self.ensure_writable("设置 AI 可读范围")?;
        self.project_config_set("ai_read_scope", scope.id())
    }
    pub fn task_bindings(&self) -> Vec<TaskBinding> {
        let stored: Vec<TaskBinding> = self.project_config_get("ai_bindings")
            .and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
        AI_TASKS.iter().map(|task| {
            stored.iter().find(|b| b.task == *task).cloned()
                .unwrap_or_else(|| TaskBinding::new(task))
        }).collect()
    }
    pub fn save_task_binding(&mut self, binding: &TaskBinding) -> Result<()> {
        self.ensure_writable("保存模型绑定")?;
        anyhow::ensure!(AI_TASKS.contains(&binding.task.as_str()),
            "未知 AI 任务类型");
        let mut all = self.task_bindings();
        let mut b = binding.clone();
        b.sanitize();
        if let Some(slot) = all.iter_mut().find(|x| x.task == b.task) {
            *slot = b;
        }
        self.project_config_set("ai_bindings", &serde_json::to_string(&all)?)
    }
    pub fn binding_for_task(&self, task: &str) -> TaskBinding {
        self.task_bindings().into_iter().find(|b| b.task == task)
            .unwrap_or_else(|| TaskBinding::new(task))
    }

    // ---- R-27 candidates ----

    pub fn record_candidate(&mut self, c: &AiCandidate) -> Result<String> {
        self.ensure_writable("记录 AI 候选")?;
        self.ensure_ai_allowed()?;
        let id = if c.id.is_empty() { new_id("cand") } else { c.id.clone() };
        self.conn.execute(
            &format!("INSERT INTO ai_candidates({CANDIDATE_COLS}) \
                      VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20)"),
            params![id, c.group_id, c.scene_id, c.lang, c.sel_start, c.sel_end,
                    c.original, content_hash(&c.original), c.candidate, c.reason,
                    c.model, c.prompt_id, c.prompt_version, c.temperature,
                    c.elapsed_ms, c.tokens_est, c.citations, "pending", "",
                    now_secs()])?;
        Ok(id)
    }

    pub fn candidates(&self, group_id: Option<&str>) -> Vec<AiCandidate> {
        let Ok(mut stmt) = self.conn.prepare(&format!(
            "SELECT {CANDIDATE_COLS} FROM ai_candidates \
             ORDER BY created_at, rowid")) else { return Vec::new() };
        let rows = stmt.query_map([], candidate_from_row);
        let mut out: Vec<AiCandidate> = match rows {
            Ok(it) => it.flatten().collect(), Err(_) => Vec::new(),
        };
        if let Some(g) = group_id { out.retain(|c| c.group_id == g); }
        out
    }

    pub fn candidate(&self, id: &str) -> Option<AiCandidate> {
        self.conn.query_row(
            &format!("SELECT {CANDIDATE_COLS} FROM ai_candidates WHERE id=?1"),
            params![id], candidate_from_row).ok()
    }

    /// Adopt a candidate (whole, or selected paragraphs when
    /// `paragraphs` is non-empty). Snapshots the body first,
    /// refuses drifted offsets, marks the AI segment.
    pub fn adopt_candidate(&mut self, id: &str,
                           paragraphs: &[usize]) -> Result<String> {
        self.ensure_writable("采纳 AI 候选")?;
        self.ensure_ai_allowed()?;
        let c = self.candidate(id)
            .ok_or_else(|| anyhow::anyhow!("候选不存在"))?;
        anyhow::ensure!(c.status == "pending", "该候选已处理（{}）", c.status);
        let body = self.read_scene_body(&c.scene_id, &c.lang);
        let (s, e) = (c.sel_start.max(0) as usize, c.sel_end.max(0) as usize);
        anyhow::ensure!(s < e && e <= body.len()
            && body.is_char_boundary(s) && body.is_char_boundary(e)
            && &body[s..e] == c.original.as_str()
            && content_hash(&c.original) == c.original_hash,
            "原文偏移已漂移（选区内容变化），拒绝错位替换；请重新生成候选");
        let replacement = if paragraphs.is_empty() {
            c.candidate.clone()
        } else {
            let paras = c.paragraphs();
            let picked: Vec<String> = paragraphs.iter()
                .filter_map(|i| paras.get(*i).cloned()).collect();
            anyhow::ensure!(!picked.is_empty(), "未选中任何候选段落");
            picked.join("\n\n")
        };
        let _ = self.insert_version(&c.scene_id, &c.lang, &body, "AI 采纳前快照");
        let mut new_body = body.clone();
        new_body.replace_range(s..e, &replacement);
        self.write_scene_body(&c.scene_id, &c.lang, &new_body)?;
        self.conn.execute(
            "UPDATE ai_candidates SET status='adopted',snapshot_body=?1 WHERE id=?2",
            params![body, id])?;
        self.record_ai_segment(&c.scene_id, &c.lang, s, s + replacement.len(),
                               &replacement, &c.model)?;
        self.log_activity(&format!("采纳 AI 候选（{}）", c.model));
        Ok(new_body)
    }

    pub fn reject_candidate(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("拒绝 AI 候选")?;
        let n = self.conn.execute(
            "UPDATE ai_candidates SET status='rejected' \
             WHERE id=?1 AND status='pending'", params![id])?;
        anyhow::ensure!(n > 0, "候选不存在或已处理");
        Ok(())
    }

    /// Roll back an adopted candidate to its pre-adoption body.
    pub fn rollback_candidate(&mut self, id: &str) -> Result<String> {
        self.ensure_writable("回退 AI 采纳")?;
        let c = self.candidate(id)
            .ok_or_else(|| anyhow::anyhow!("候选不存在"))?;
        anyhow::ensure!(c.status == "adopted" && !c.snapshot_body.is_empty(),
            "该候选未采纳或无采纳前快照");
        let current = self.read_scene_body(&c.scene_id, &c.lang);
        let _ = self.insert_version(&c.scene_id, &c.lang, &current, "AI 回退前快照");
        self.write_scene_body(&c.scene_id, &c.lang, &c.snapshot_body)?;
        self.conn.execute(
            "UPDATE ai_candidates SET status='rolled-back' WHERE id=?1",
            params![id])?;
        Ok(c.snapshot_body)
    }

    // ---- R-28 prompt lab / eval ----

    pub fn prompt_experiments(&self) -> Vec<PromptExperiment> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,name,task,body,version,variables,parent_id,created_at \
             FROM prompt_experiments ORDER BY created_at DESC, rowid DESC")
        else { return Vec::new() };
        match stmt.query_map([], |r| Ok(PromptExperiment {
            id: r.get(0)?, name: r.get(1)?, task: r.get(2)?, body: r.get(3)?,
            version: r.get(4)?, variables: r.get(5)?, parent_id: r.get(6)?,
            created_at: r.get(7)?,
        })) { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    /// Save a prompt template; same name+task creates the next
    /// version (history kept, parent linked).
    pub fn save_prompt_experiment(&mut self, name: &str, task: &str,
                                  body: &str, variables: &str)
        -> Result<PromptExperiment> {
        self.ensure_writable("保存提示词模板")?;
        anyhow::ensure!(!name.trim().is_empty() && !body.trim().is_empty(),
            "模板名与内容不能为空");
        let prev = self.prompt_experiments().into_iter()
            .find(|e| e.name == name.trim() && e.task == task);
        let exp = PromptExperiment {
            id: new_id("prompt"), name: name.trim().into(), task: task.into(),
            body: body.into(),
            version: prev.as_ref().map(|p| p.version + 1).unwrap_or(1),
            variables: variables.into(),
            parent_id: prev.map(|p| p.id).unwrap_or_default(),
            created_at: now_secs(),
        };
        self.conn.execute(
            "INSERT INTO prompt_experiments(id,name,task,body,version,variables,parent_id,created_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![exp.id, exp.name, exp.task, exp.body, exp.version,
                    exp.variables, exp.parent_id, exp.created_at])?;
        Ok(exp)
    }

    pub fn save_eval_run(&mut self, model: &str, prompt_version: &str,
                         results: &[EvalResult], note: &str) -> Result<String> {
        self.ensure_writable("保存评测结果")?;
        anyhow::ensure!(!model.trim().is_empty() && !results.is_empty(),
            "无模型/无结果时不保存评测（不伪造分数）");
        let id = new_id("eval");
        self.conn.execute(
            "INSERT INTO ai_eval_runs(id,created_at,model,prompt_version,results,note) \
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![id, now_secs(), model, prompt_version,
                    serde_json::to_string(results)?, note])?;
        Ok(id)
    }

    pub fn eval_runs(&self, limit: usize) -> Vec<EvalRun> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,created_at,model,prompt_version,results,note \
             FROM ai_eval_runs ORDER BY created_at DESC, rowid DESC LIMIT ?1")
        else { return Vec::new() };
        match stmt.query_map(params![limit as i64], |r| Ok(EvalRun {
            id: r.get(0)?, created_at: r.get(1)?, model: r.get(2)?,
            prompt_version: r.get(3)?,
            results: serde_json::from_str(&r.get::<_, String>(4)?)
                .unwrap_or_default(),
            note: r.get(5)?,
        })) { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    // ---- R-29 hybrid retrieval / index panel ----

    pub fn chunk_strategy(&self) -> ChunkStrategy {
        let mut s: ChunkStrategy = self.project_config_get("chunk_strategy")
            .and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
        s.sanitize();
        s
    }
    pub fn save_chunk_strategy(&mut self, strategy: &ChunkStrategy) -> Result<()> {
        self.ensure_writable("保存分块策略")?;
        let mut s = strategy.clone();
        s.sanitize();
        self.project_config_set("chunk_strategy", &serde_json::to_string(&s)?)
    }

    pub fn index_panel_state(&self, model: &str, failed: usize) -> IndexPanelState {
        let detail = self.embedding_detail(model);
        let state = self.index_state();
        IndexPanelState {
            indexed: detail.indexed, pending: detail.stale, failed,
            total: detail.total, dim: detail.dim, model: model.into(),
            last_status: state.map(|s| s.last_status).unwrap_or_default(),
            strategy: self.chunk_strategy(),
        }
    }

    fn rich_lexical(&self, query: &str, limit: usize,
                    scope: &SearchScope) -> Vec<RichCitation> {
        self.lexical_search_scoped(query, limit, scope).into_iter().map(|c| {
            let (offset, stale) = if c.kind == "scene" {
                let body = self.read_scene_body(&c.id, "zh");
                let head: String = c.snippet.chars().take(12).collect();
                (body.find(&head).map(|i| i as i64).unwrap_or(-1), false)
            } else { (-1, false) };
            RichCitation {
                source_label: format!("词法 · {}", c.title),
                kind: c.kind, id: c.id, chapter_id: c.chapter_id,
                title: c.title, snippet: c.snippet, score: c.score,
                chunk_index: -1, char_offset: offset, stale,
            }
        }).collect()
    }

    fn rich_semantic(&self, query_vec: &[f32], model: &str, limit: usize,
                     scope: &SearchScope) -> Vec<RichCitation> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT doc_key,kind,entity_id,chapter_id,title,content,content_hash,vector \
             FROM embeddings WHERE model=?1") else { return Vec::new() };
        let rows = stmt.query_map(params![model], |r| Ok((
            r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
            r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?,
            r.get::<_, String>(6)?, r.get::<_, Vec<u8>>(7)?,
        )));
        let docs = self.embed_documents();
        let mut out: Vec<RichCitation> = Vec::new();
        if let Ok(it) = rows {
            for (doc_key, kind, id, chapter_id, title, content, hash, blob)
                in it.flatten() {
                if !scope.allows(&kind, &id) { continue; }
                let score = cosine_similarity(query_vec, &blob_to_vec(&blob));
                if score <= 0.0 { continue; }
                let chunk_index = doc_key.rsplit(':').next()
                    .and_then(|n| n.parse::<i64>().ok()).unwrap_or(-1);
                // stale when the live document chunk hash differs
                let stale = docs.iter().find(|d| d.doc_key == doc_key)
                    .map(|d| d.content_hash != hash).unwrap_or(true);
                let offset = if kind == "scene" {
                    let body = self.read_scene_body(&id, "zh");
                    let head: String = content.chars().skip_while(|c| *c == '\n')
                        .take(12).collect();
                    body.find(&head).map(|i| i as i64).unwrap_or(-1)
                } else { -1 };
                out.push(RichCitation {
                    source_label: format!("语义 · {title} · 块{chunk_index}"),
                    kind, id, chapter_id, title,
                    snippet: content.chars().take(90).collect::<String>()
                        .replace('\n', " "),
                    score, chunk_index, char_offset: offset, stale,
                });
            }
        }
        out.sort_by(|a, b| b.score.partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal));
        out.truncate(limit);
        out
    }

    /// Hybrid retrieval. Semantic/hybrid without a real query
    /// vector degrade honestly: hybrid returns lexical results
    /// labelled as such; semantic returns empty (caller shows
    /// 语义未测）. Never fabricates vectors.
    pub fn hybrid_search(&self, query: &str, mode: RetrievalMode,
                         query_vec: Option<&[f32]>, embed_model: &str,
                         limit: usize, scope: &SearchScope)
        -> Vec<RichCitation> {
        match mode {
            RetrievalMode::Lexical => self.rich_lexical(query, limit, scope),
            RetrievalMode::Semantic => match query_vec {
                Some(v) => self.rich_semantic(v, embed_model, limit, scope),
                None => Vec::new(),
            },
            RetrievalMode::Hybrid => {
                let lexical = self.rich_lexical(query, limit * 2, scope);
                match query_vec {
                    Some(v) => {
                        let semantic = self.rich_semantic(
                            v, embed_model, limit * 2, scope);
                        rrf_fuse(&lexical, &semantic, 60.0, limit)
                    }
                    None => {
                        let mut out = lexical;
                        out.truncate(limit);
                        for c in &mut out {
                            c.source_label.push_str("（混合降级：无查询向量，语义未测）");
                        }
                        out
                    }
                }
            }
        }
    }

    pub fn record_recall_metrics(&mut self, method: &str,
                                 report: &RecallReport) -> Result<()> {
        self.ensure_writable("记录召回评测")?;
        let (recall, mrr) = recall_metrics(report);
        let value = serde_json::json!({
            "method": method, "k": report.k, "recall_at_k": recall,
            "mrr": mrr, "at": now_secs(),
            "note": if method.contains("语义") { "" } else { "词法口径" },
        });
        self.project_config_set(&format!("recall_metrics:{method}"),
                                &value.to_string())
    }

    // ---- R-30 style cards / AI segments ----

    pub fn style_cards(&self) -> Vec<StyleCard> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,name,sample,note,created_at FROM style_cards \
             ORDER BY created_at") else { return Vec::new() };
        match stmt.query_map([], |r| Ok(StyleCard {
            id: r.get(0)?, name: r.get(1)?, sample: r.get(2)?,
            note: r.get(3)?, created_at: r.get(4)?,
        })) { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn save_style_card(&mut self, name: &str, sample: &str,
                           note: &str) -> Result<StyleCard> {
        self.ensure_writable("保存写法样本卡")?;
        anyhow::ensure!(!name.trim().is_empty() && !sample.trim().is_empty(),
            "样本卡名称与样本不能为空");
        let card = StyleCard { id: new_id("style"), name: name.trim().into(),
            sample: sample.into(), note: note.into(), created_at: now_secs() };
        self.conn.execute(
            "INSERT INTO style_cards(id,name,sample,note,created_at) \
             VALUES(?1,?2,?3,?4,?5)",
            params![card.id, card.name, card.sample, card.note, card.created_at])?;
        Ok(card)
    }

    pub fn delete_style_card(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除写法样本卡")?;
        self.conn.execute("DELETE FROM style_cards WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn record_ai_segment(&mut self, scene_id: &str, lang: &str,
                             start: usize, end: usize, text: &str,
                             model: &str) -> Result<String> {
        self.ensure_writable("标记 AI 段落")?;
        let id = new_id("aiseg");
        self.conn.execute(
            "INSERT INTO ai_segments(id,scene_id,lang,start,end,text_hash,model,created_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![id, scene_id, lang, start as i64, end as i64,
                    content_hash(text), model, now_secs()])?;
        Ok(id)
    }

    pub fn ai_segments(&self, scene_id: &str, lang: &str) -> Vec<AiSegment> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,scene_id,lang,start,end,text_hash,model,created_at \
             FROM ai_segments WHERE scene_id=?1 AND lang=?2 ORDER BY start")
        else { return Vec::new() };
        match stmt.query_map(params![scene_id, lang], |r| Ok(AiSegment {
            id: r.get(0)?, scene_id: r.get(1)?, lang: r.get(2)?,
            start: r.get(3)?, end: r.get(4)?, text_hash: r.get(5)?,
            model: r.get(6)?, created_at: r.get(7)?,
        })) { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    /// Scene body for export under an AI-content mode
    /// (all / exclude / only).
    pub fn ai_export_text(&self, scene_id: &str, lang: &str, mode: &str) -> String {
        let body = self.read_scene_body(scene_id, lang);
        if mode == "all" { return body; }
        transform_ai_segments(&body, &self.ai_segments(scene_id, lang), mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn candidate(scene_id: &str, original: &str, text: &str,
                 start: i64, group: &str) -> AiCandidate {
        AiCandidate {
            group_id: group.into(), scene_id: scene_id.into(), lang: "zh".into(),
            sel_start: start, sel_end: start + original.len() as i64,
            original: original.into(), candidate: text.into(),
            model: "qwen3:4b".into(), prompt_id: "selection-rewrite".into(),
            prompt_version: "1.0".into(), temperature: 0.7, elapsed_ms: 120,
            tokens_est: 42, citations: "[1] 人物档案".into(),
            ..Default::default()
        }
    }

    #[test]
    fn multi_candidate_adopt_partial_reject_rollback_drift() {
        let root = temp_root("candidates");
        let mut p = Project::create(&root, "候选", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        p.write_scene_body(&sc.id, "zh", "林晚舟望着灯塔，雾漫过来。").unwrap();
        assert_eq!(candidate_temperatures(3).unwrap().len(), 3);
        assert!(candidate_temperatures(5).is_err());
        let body = p.read_scene_body(&sc.id, "zh");
        let start = body.find("望着灯塔").unwrap() as i64;
        let group = new_id("grp");
        let a = p.record_candidate(&candidate(&sc.id, "望着灯塔",
            "凝望灯塔", start, &group)).unwrap();
        let b = p.record_candidate(&candidate(&sc.id, "望着灯塔",
            "望向灯塔的光\n\n雾更浓了", start, &group)).unwrap();
        let c = p.record_candidate(&candidate(&sc.id, "望着灯塔",
            "看着灯塔", start, &group)).unwrap();
        assert_eq!(p.candidates(Some(&group)).len(), 3);
        // candidates do not touch the manuscript until adopted
        assert_eq!(p.read_scene_body(&sc.id, "zh"), body);
        // partial-paragraph adoption of B (first paragraph only)
        p.adopt_candidate(&b, &[0]).unwrap();
        assert!(p.read_scene_body(&sc.id, "zh").contains("望向灯塔的光"));
        assert!(!p.read_scene_body(&sc.id, "zh").contains("雾更浓了"));
        // AI segment marked + export exclusion works
        assert_eq!(p.ai_segments(&sc.id, "zh").len(), 1);
        assert!(!p.ai_export_text(&sc.id, "zh", "exclude").contains("望向灯塔的光"));
        assert!(p.ai_export_text(&sc.id, "zh", "only").contains("望向灯塔的光"));
        // other candidates independent: reject A, C now drifted
        p.reject_candidate(&a).unwrap();
        assert!(p.adopt_candidate(&c, &[]).is_err(), "drift must refuse");
        // rollback B restores original
        p.rollback_candidate(&b).unwrap();
        assert_eq!(p.read_scene_body(&sc.id, "zh"), body);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn model_bindings_remote_privacy_and_failures() {
        let root = temp_root("ai-config");
        let mut p = Project::create(&root, "模型", "", "中文", 0).unwrap();
        // bindings default + save
        assert_eq!(p.task_bindings().len(), 5);
        let mut binding = p.binding_for_task("rewrite");
        binding.model = "qwen3:4b".into();
        binding.temperature = 9.0; // sanitized
        p.save_task_binding(&binding).unwrap();
        assert_eq!(p.binding_for_task("rewrite").model, "qwen3:4b");
        assert!(p.binding_for_task("rewrite").temperature <= 2.0);
        // remote default off: generate refuses without network
        let cfg = RemoteConfig::default();
        assert!(!cfg.enabled);
        assert!(generate_remote(&cfg, "hi", 0.7, 5).is_err());
        // key storage: 0600 file under data root, redacted debug,
        // never in project dir
        let cfg = RemoteConfig { enabled: true,
            base_url: "http://127.0.0.1:9/v1".into(), model: "m".into(),
            api_key: "sk-test-secret".into() };
        cfg.save(&root).unwrap();
        let loaded = RemoteConfig::load(&root);
        assert_eq!(loaded.api_key, "sk-test-secret");
        assert!(!format!("{cfg:?}").contains("sk-test-secret"));
        assert!(!remote_request_body(&cfg, "hi", 0.7).contains("sk-test-secret"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(RemoteConfig::path(&root))
                .unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // v2.0.0 https via rustls: an unresolvable host fails
        // before any plaintext is sent; chunked decoding works.
        let https = RemoteConfig {
            base_url: "https://invalid.invalid/v1".into(), ..cfg.clone() };
        assert!(generate_remote(&https, "hi", 0.7, 5).is_err());
        assert_eq!(dechunk("5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"),
                   "hello world");
        // failure taxonomy + copyable fixes
        assert_eq!(classify_ai_failure("connection refused"), AiFailureKind::NotConnected);
        assert_eq!(classify_ai_failure("model 'x' not found"), AiFailureKind::ModelMissing);
        assert_eq!(classify_ai_failure("embedding 超时（>120 秒）"), AiFailureKind::Timeout);
        assert_eq!(classify_ai_failure("context length exceeded"), AiFailureKind::ContextOverflow);
        assert_eq!(classify_ai_failure("模型返回为空"), AiFailureKind::FormatError);
        assert!(AiFailureKind::ModelMissing.fix_suggestion("127.0.0.1:11434", "bge-m3")
            .contains("ollama pull bge-m3"));
        // privacy preview + project AI disable
        let preview = PrivacyPreview::new("本机 Ollama 127.0.0.1:11434",
            "qwen3:4b", "雾港的雾", "仅选中文本", vec!["选区".into()]);
        assert!(preview.describe().contains("4 字符"));
        p.set_ai_disabled(true).unwrap();
        assert!(p.ensure_ai_allowed().is_err());
        p.set_ai_disabled(false).unwrap();
        assert!(p.ensure_ai_allowed().is_ok());
        // tags/show parsing
        let models = parse_tags_detailed(
            r#"{"models":[{"name":"qwen3:4b","size":123,"modified_at":"2026-01-01","details":{"parameter_size":"4B","quantization_level":"Q4"}}]}"#, 99);
        assert_eq!(models[0].parameter_size, "4B");
        assert_eq!(models[0].last_checked, 99);
        assert_eq!(parse_show_context(
            r#"{"model_info":{"qwen3.context_length":32768}}"#), 32768);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn prompt_lab_versions_ab_and_eval_board() {
        let root = temp_root("prompt-eval");
        let mut p = Project::create(&root, "实验台", "", "中文", 0).unwrap();
        let v1 = p.save_prompt_experiment("林晚舟语气", "rewrite",
            "以林晚舟第一人称改写：{text}", r#"{"text":"雾散了"}"#).unwrap();
        let v2 = p.save_prompt_experiment("林晚舟语气", "rewrite",
            "保持林晚舟第一人称与意象改写：{text}", r#"{"text":"雾散了"}"#).unwrap();
        assert_eq!((v1.version, v2.version), (1, 2));
        assert_eq!(v2.parent_id, v1.id);
        assert_eq!(fill_prompt_variables(&v2.body, &v2.variables),
                   "保持林晚舟第一人称与意象改写：雾散了");
        assert!(fill_prompt_variables("{unknown}", "{}").contains("{unknown}"));
        // eval scoring deterministic; save requires real results
        assert!(p.save_eval_run("", "1.0", &[], "").is_err());
        let results: Vec<EvalResult> = EVAL_CASES.iter().map(|case| {
            score_eval_case(case, match case.id {
                "char-consistency" => "父亲失踪",
                "term-translation" => "Fog Harbor lighthouse",
                "rewrite-style" => "我凝望灯塔",
                "rag-citation" => "不可信 [1]",
                "format-obey" => "【建议】雾散【原因】凝练",
                _ => "资料未记载",
            })
        }).collect();
        assert!(results.iter().all(|r| r.passed), "{results:?}");
        let bad = score_eval_case(&EVAL_CASES[0], "父亲已去世");
        assert!(!bad.passed);
        p.save_eval_run("qwen3:4b", "1.0", &results, "基线").unwrap();
        let runs = p.eval_runs(5);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].pass_rate(), 1.0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn hybrid_rrf_chunking_recall_and_boundaries() {
        let root = temp_root("hybrid");
        let mut p = Project::create(&root, "混合", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        p.write_scene_body(&sc.id, "zh",
            "林晚舟望着雾港灯塔，三张船票在口袋里。雾中人只说一半真话。").unwrap();
        // lexical rich citation with offset
        let lex = p.hybrid_search("雾港灯塔", RetrievalMode::Lexical,
                                  None, "bge-m3", 5, &SearchScope::whole());
        assert!(!lex.is_empty());
        assert!(lex[0].source_label.contains("词法"));
        // semantic without vector: empty, not fabricated
        assert!(p.hybrid_search("雾港", RetrievalMode::Semantic,
                                None, "bge-m3", 5, &SearchScope::whole()).is_empty());
        // hybrid without vector: lexical, labelled degraded
        let hyb = p.hybrid_search("雾港灯塔", RetrievalMode::Hybrid,
                                  None, "bge-m3", 5, &SearchScope::whole());
        assert!(hyb[0].source_label.contains("语义未测"));
        // RRF fusion math
        let mk = |id: &str, title: &str| RichCitation {
            kind: "scene".into(), id: id.into(), title: title.into(),
            source_label: "x".into(), chunk_index: -1, char_offset: -1,
            ..Default::default() };
        let fused = rrf_fuse(&[mk("a", "A"), mk("b", "B")],
                             &[mk("b", "B"), mk("c", "C")], 60.0, 3);
        assert_eq!(fused[0].id, "b", "in both lists ranks first");
        // chunk strategies
        let text = "# 第一章\n\n雾港的雾。\n\n灯塔亮了。\n\n## 第二节\n\n船靠岸了。";
        let heading = chunk_with_strategy(text, &ChunkStrategy {
            mode: "heading".into(), max_chars: 800, overlap_chars: 0 });
        assert_eq!(heading.len(), 2);
        let fixed = chunk_with_strategy(&"雾".repeat(250), &ChunkStrategy {
            mode: "fixed".into(), max_chars: 100, overlap_chars: 20 });
        assert_eq!(fixed.len(), 3);
        let para = chunk_with_strategy(text, &ChunkStrategy::default());
        assert!(!para.is_empty() && para[0].0 == 0);
        p.save_chunk_strategy(&ChunkStrategy { mode: "fixed".into(),
            max_chars: 500, overlap_chars: 50 }).unwrap();
        assert_eq!(p.chunk_strategy().mode, "fixed");
        let panel = p.index_panel_state("bge-m3", 2);
        assert_eq!(panel.failed, 2);
        assert!(panel.describe().contains("失败 2"));
        // index control pause/cancel
        let control = IndexControl::default();
        assert_eq!(control.state(), "running");
        control.pause();
        assert_eq!(control.state(), "paused");
        control.resume();
        control.cancel();
        assert_eq!(control.state(), "cancelled");
        // read scope default minimal
        assert_eq!(p.ai_read_scope(), AiReadScope::Selection);
        p.set_ai_read_scope(AiReadScope::Project).unwrap();
        assert!(p.ai_read_scope().search_scope(None).whole_project);
        // style card explicit-only fragment
        let card = p.save_style_card("冷峻短句", "雾散了。船没来。", "").unwrap();
        assert!(style_card_prompt(&card).contains("用户明确选择引用"));
        p.delete_style_card(&card.id).unwrap();
        assert!(p.style_cards().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
