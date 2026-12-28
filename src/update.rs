//! v2.1.0 automatic update reminder (user-requested).
//!
//! On startup (unless disabled in Professional → 更新分发) a
//! background thread performs ONE GET of version information and
//! stays completely silent on any failure — no network, DNS
//! failure, timeout, or a private GitHub repository answering
//! 404 to unauthenticated requests all mean "no reminder", never
//! an error dialog. Only a strictly newer version produces a
//! toast + status-bar entry with an "open download page" button.
//! Nothing is downloaded or installed automatically; the user
//! confirms, downloads, and verifies SHA256 via the existing
//! manual path (`store::check_update_manifest` /
//! `verify_file_sha256`, reused here).
//!
//! Privacy: the request is a plain GET with a generic
//! User-Agent. No project data, no identifiers, no telemetry —
//! the server sees only what any HTTP request reveals (IP +
//! user agent). The check can be switched off, and the source
//! URL can be changed (layout.json `update_url`).
//!
//! Accepted payloads:
//! 1. Novel Studio manifest (`version.json`):
//!    `{"version":"2.2.0","url":"…","sha256":"…","notes":"…"}`
//! 2. GitHub Releases API (`/repos/{owner}/{repo}/releases/latest`):
//!    `tag_name` / `html_url` / `body`; a 64-hex SHA256 found in
//!    the release notes is surfaced for verification. NOTE: for
//!    a PRIVATE repository this endpoint returns 404 without
//!    credentials, so the reminder simply never fires until the
//!    repo is public or `update_url` points at a reachable
//!    manifest. We deliberately do not embed any token.

use anyhow::{Context, Result};
use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use crate::store::{UpdateCheck, check_update_manifest};

/// Default update source: GitHub Releases of the project repo.
/// Private-repo 404 is handled silently (see module docs).
pub const DEFAULT_UPDATE_URL: &str =
    "https://api.github.com/repos/xeoriam/Novel-Studio/releases/latest";

/// Where the "打开下载页" button goes when a manifest carries
/// no URL of its own.
pub const DEFAULT_DOWNLOAD_PAGE: &str =
    "https://github.com/xeoriam/Novel-Studio/releases";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const READ_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_BODY: usize = 256 * 1024;
const MAX_REDIRECTS: usize = 3;

/// Effective source URL: user-configured wins, empty = default.
pub fn effective_url(configured: &str) -> String {
    let c = configured.trim();
    if c.is_empty() { DEFAULT_UPDATE_URL.into() } else { c.into() }
}

/// Normalise either payload shape into manifest JSON, then run
/// the existing manual-check logic (version compare, SHA256
/// guidance, rollback notes) unchanged.
pub fn parse_update_payload(current: &str, payload: &str) -> Result<UpdateCheck> {
    let v: serde_json::Value =
        serde_json::from_str(payload).context("更新源返回的不是有效 JSON")?;
    if v.get("version").and_then(|x| x.as_str()).is_some() {
        return check_update_manifest(current, payload);
    }
    // GitHub Releases API shape.
    let tag = v.get("tag_name").and_then(|x| x.as_str())
        .context("更新源缺少 version / tag_name")?;
    let version = tag.trim().trim_start_matches('v').to_string();
    anyhow::ensure!(!version.is_empty(), "更新源版本号为空");
    let url = v.get("html_url").and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_DOWNLOAD_PAGE);
    let notes = v.get("body").and_then(|x| x.as_str()).unwrap_or("");
    let sha256 = find_sha256(notes).unwrap_or_default();
    let manifest = serde_json::json!({
        "version": version, "url": url, "sha256": sha256,
        "notes": notes.chars().take(2000).collect::<String>(),
    });
    check_update_manifest(current, &manifest.to_string())
}

/// First standalone 64-hex token in release notes, if any.
pub fn find_sha256(text: &str) -> Option<String> {
    for token in text.split(|c: char| !c.is_ascii_hexdigit()) {
        if token.len() == 64 {
            return Some(token.to_lowercase());
        }
    }
    None
}

/// Should this result remind the user? Only strictly newer and
/// not a version the user chose to skip.
pub fn should_remind(check: &UpdateCheck, dismissed_version: &str) -> bool {
    check.available && check.latest != dismissed_version.trim().trim_start_matches('v')
}

struct ParsedUrl {
    https: bool,
    host: String,
    port: u16,
    path: String,
}

fn parse_url(url: &str) -> Result<ParsedUrl> {
    let (https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        anyhow::bail!("更新源 URL 须以 https:// 开头: {url}");
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    anyhow::ensure!(!authority.contains('@'),
        "更新源 URL 不接受内嵌凭据（不保存任何 token）");
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
            (h.to_string(), p.parse::<u16>().context("更新源端口无效")?)
        }
        _ => (authority.to_string(), if https { 443 } else { 80 }),
    };
    anyhow::ensure!(!host.is_empty(), "更新源主机为空");
    if !https {
        // Plaintext only for loopback (local manifest testing);
        // never downgrade a remote source.
        anyhow::ensure!(
            host == "127.0.0.1" || host == "localhost" || host == "::1",
            "远程更新源必须使用 https（不降级明文）: {url}");
    }
    Ok(ParsedUrl { https, host, port, path })
}

fn http_get_once(url: &str, current_version: &str) -> Result<(u16, Option<String>, String)> {
    use std::net::ToSocketAddrs;
    let u = parse_url(url)?;
    let hostport = if (u.https && u.port == 443) || (!u.https && u.port == 80) {
        u.host.clone()
    } else {
        format!("{}:{}", u.host, u.port)
    };
    let req = format!(
        "GET {} HTTP/1.1\r\nHost: {hostport}\r\n\
         User-Agent: novel-studio/{current_version}\r\n\
         Accept: application/json\r\nConnection: close\r\n\r\n",
        u.path);
    let addr = (u.host.as_str(), u.port)
        .to_socket_addrs()
        .map_err(|e| anyhow::anyhow!("更新源地址解析失败（{}）: {e}", u.host))?
        .next()
        .ok_or_else(|| anyhow::anyhow!("更新源地址解析为空（{}）", u.host))?;
    let mut tcp = std::net::TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
        .map_err(|e| anyhow::anyhow!("连接更新源失败: {e}"))?;
    tcp.set_read_timeout(Some(READ_TIMEOUT))?;
    tcp.set_write_timeout(Some(READ_TIMEOUT))?;
    let mut raw: Vec<u8> = Vec::new();
    if u.https {
        let roots = rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let config = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let server_name = rustls::pki_types::ServerName::try_from(u.host.clone())
            .map_err(|_| anyhow::anyhow!("更新源主机名无效（TLS）: {}", u.host))?;
        let conn = rustls::ClientConnection::new(
            std::sync::Arc::new(config), server_name)
            .map_err(|e| anyhow::anyhow!("TLS 连接建立失败: {e}"))?;
        let mut tls = rustls::StreamOwned::new(conn, tcp);
        tls.write_all(req.as_bytes())?;
        read_capped(&mut tls, &mut raw)?;
    } else {
        tcp.write_all(req.as_bytes())?;
        read_capped(&mut tcp, &mut raw)?;
    }
    let resp = String::from_utf8_lossy(&raw).into_owned();
    let pos = resp.find("\r\n\r\n")
        .ok_or_else(|| anyhow::anyhow!("更新源响应格式异常"))?;
    let (head, payload) = resp.split_at(pos + 4);
    let status: u16 = head.split_whitespace().nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow::anyhow!("更新源响应缺少状态码"))?;
    let location = head.lines().skip(1).find_map(|l| {
        let (k, val) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case("location")
            .then(|| val.trim().to_string())
    });
    let body = if head.to_lowercase().contains("transfer-encoding: chunked") {
        crate::ai::dechunk(payload)
    } else {
        payload.to_string()
    };
    Ok((status, location, body))
}

fn read_capped(stream: &mut impl Read, out: &mut Vec<u8>) -> Result<()> {
    let mut buf = [0u8; 8192];
    loop {
        let n = stream.read(&mut buf)?;
        if n == 0 { break; }
        out.extend_from_slice(&buf[..n]);
        anyhow::ensure!(out.len() <= MAX_BODY + 16384,
            "更新源响应过大，已放弃");
    }
    Ok(())
}

/// One GET (following ≤3 redirects, https preserved by
/// parse_url's rules), returning the version payload text.
/// Any non-200 — including private-repo 404 — is an error the
/// automatic path swallows silently.
pub fn fetch_update_payload(url: &str, current_version: &str) -> Result<String> {
    let mut current = url.trim().to_string();
    for _ in 0..=MAX_REDIRECTS {
        let (status, location, body) = http_get_once(&current, current_version)?;
        match status {
            200 => {
                anyhow::ensure!(body.len() <= MAX_BODY, "更新清单过大，已放弃");
                return Ok(body);
            }
            301 | 302 | 303 | 307 | 308 => {
                let loc = location
                    .ok_or_else(|| anyhow::anyhow!("更新源重定向缺少 Location"))?;
                current = resolve_redirect(&current, &loc)?;
            }
            404 => anyhow::bail!(
                "更新源返回 404（私有仓库未认证访问即如此，或尚无 Release）"),
            other => anyhow::bail!("更新源 HTTP {other}"),
        }
    }
    anyhow::bail!("更新源重定向过多")
}

fn resolve_redirect(base: &str, location: &str) -> Result<String> {
    if location.starts_with("https://") || location.starts_with("http://") {
        return Ok(location.into());
    }
    let u = parse_url(base)?;
    let scheme = if u.https { "https" } else { "http" };
    if let Some(rest) = location.strip_prefix("//") {
        return Ok(format!("{scheme}://{rest}"));
    }
    anyhow::ensure!(location.starts_with('/'), "不支持的相对重定向: {location}");
    let hostport = if (u.https && u.port == 443) || (!u.https && u.port == 80) {
        u.host.clone()
    } else {
        format!("{}:{}", u.host, u.port)
    };
    Ok(format!("{scheme}://{hostport}{location}"))
}

/// Blocking check (call on a worker thread only).
pub fn check_for_update(current: &str, configured_url: &str) -> Result<UpdateCheck> {
    let url = effective_url(configured_url);
    let payload = fetch_update_payload(&url, current)?;
    parse_update_payload(current, &payload)
}

/// Spawn the background check; result arrives on the channel.
/// The automatic caller ignores `Err` entirely (silent), the
/// manual "立即检查" caller surfaces it.
pub fn spawn_check(
    current: String,
    configured_url: String,
) -> Receiver<Result<UpdateCheck, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let result = check_for_update(&current, &configured_url)
            .map_err(|e| format!("{e}"));
        let _ = tx.send(result);
    });
    rx
}

/// Open the download page in the system browser. URL comes
/// from the manifest/release; only http(s) is ever passed to
/// xdg-open, as a single argv (no shell).
pub fn open_download_page(url: &str) -> Result<()> {
    let url = if url.trim().is_empty() { DEFAULT_DOWNLOAD_PAGE } else { url.trim() };
    anyhow::ensure!(
        url.starts_with("https://") || url.starts_with("http://"),
        "下载页地址不合法: {url}");
    std::process::Command::new("xdg-open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("无法启动浏览器（xdg-open）")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_payload_newer_and_same() {
        let c = parse_update_payload("2.1.0",
            r#"{"version":"2.2.0","url":"https://example.invalid/dl","sha256":"ab","notes":"新"}"#)
            .unwrap();
        assert!(c.available && c.latest == "2.2.0" && c.sha256 == "ab");
        let same = parse_update_payload("2.1.0",
            r#"{"version":"2.1.0"}"#).unwrap();
        assert!(!same.available);
        let older = parse_update_payload("2.1.0",
            r#"{"version":"2.0.0"}"#).unwrap();
        assert!(!older.available);
    }

    #[test]
    fn github_release_payload_with_sha_in_notes() {
        let sha = "a".repeat(64);
        let payload = format!(
            r#"{{"tag_name":"v2.2.0","html_url":"https://github.com/x/y/releases/tag/v2.2.0","body":"更新说明\nSHA256: {sha}\n"}}"#);
        let c = parse_update_payload("2.1.0", &payload).unwrap();
        assert!(c.available && c.latest == "2.2.0");
        assert_eq!(c.sha256, sha);
        assert!(c.url.contains("releases/tag/v2.2.0"));
        assert!(c.guidance.contains("SHA256"));
        // No sha in notes -> empty, guidance says check release page.
        let c2 = parse_update_payload("2.1.0",
            r#"{"tag_name":"2.2.0","body":"notes"}"#).unwrap();
        assert!(c2.sha256.is_empty());
        assert_eq!(c2.url, DEFAULT_DOWNLOAD_PAGE);
    }

    #[test]
    fn invalid_payloads_error_not_panic() {
        assert!(parse_update_payload("2.1.0", "not json").is_err());
        assert!(parse_update_payload("2.1.0", r#"{"message":"Not Found"}"#).is_err());
        assert!(parse_update_payload("2.1.0", r#"{"tag_name":""}"#).is_err());
    }

    #[test]
    fn url_rules_https_and_no_credentials() {
        assert!(parse_url(DEFAULT_UPDATE_URL).is_ok());
        assert!(parse_url("http://example.com/version.json").is_err());
        assert!(parse_url("http://127.0.0.1:8765/version.json").is_ok());
        assert!(parse_url("https://user:token@github.com/x").is_err());
        assert!(parse_url("ftp://example.com/x").is_err());
        assert_eq!(effective_url(""), DEFAULT_UPDATE_URL);
        assert_eq!(effective_url(" https://example.com/v.json "),
                   "https://example.com/v.json");
    }

    #[test]
    fn remind_only_newer_and_not_dismissed() {
        let c = parse_update_payload("2.1.0",
            r#"{"version":"2.2.0"}"#).unwrap();
        assert!(should_remind(&c, ""));
        assert!(!should_remind(&c, "2.2.0"));
        assert!(!should_remind(&c, "v2.2.0"));
        assert!(should_remind(&c, "2.1.5"));
    }

    #[test]
    fn redirect_resolution() {
        assert_eq!(
            resolve_redirect("https://raw.example.com/a/b.json", "/c.json").unwrap(),
            "https://raw.example.com/c.json");
        assert_eq!(
            resolve_redirect("https://a.example.com/x", "https://b.example.com/y").unwrap(),
            "https://b.example.com/y");
        assert!(resolve_redirect("https://a.example.com/x", "relative").is_err());
    }

    #[test]
    fn local_manifest_server_round_trip_and_404() {
        // Loopback HTTP server: proves GET wiring, chunked/plain
        // body handling and 404-as-error (private repo shape)
        // without any external network.
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut s, _) = listener.accept().unwrap();
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                assert!(req.starts_with("GET /version.json"), "{req}");
                assert!(req.contains("User-Agent: novel-studio/2.1.0"));
                if req.contains("x-missing") {
                    unreachable!();
                }
                // First request serves the manifest, second 404s
                // based on a marker file-free counter via path is
                // overkill; both paths hit /version.json, so use
                // connection order through a static.
                static COUNT: std::sync::atomic::AtomicUsize =
                    std::sync::atomic::AtomicUsize::new(0);
                let i = COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if i == 0 {
                    let body = r#"{"version":"9.9.9","url":"https://example.invalid/dl","notes":"t"}"#;
                    let _ = s.write_all(format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()).as_bytes());
                } else {
                    let _ = s.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
                }
            }
        });
        let url = format!("http://127.0.0.1:{port}/version.json");
        let c = check_for_update("2.1.0", &url).unwrap();
        assert!(c.available && c.latest == "9.9.9");
        let err = check_for_update("2.1.0", &url).unwrap_err();
        assert!(format!("{err}").contains("404"), "{err}");
        server.join().unwrap();
    }
}
