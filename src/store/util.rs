//! Small shared helpers: paths, atomic writes, checksums, diffs,
//! word counting and text utilities.

use anyhow::{Context, Result};
use crate::ai::rag::content_hash;
use crate::store::types::ParaPair;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn data_root() -> PathBuf {
    if let Ok(v) = std::env::var("NOVEL_STUDIO_HOME") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join("NovelStudio")
}


/// Atomic file write (v0.6.0): write to a temp file in the same
/// directory, fsync, then rename over the target and fsync the
/// directory. A crash or disk-full mid-write therefore leaves either
/// the old file or the complete new file — never a half-written one.
/// On failure the temp file is removed and the original is untouched.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    std::fs::create_dir_all(&parent)
        .with_context(|| format!("创建目录失败: {}", parent.display()))?;
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let tmp = parent.join(format!(".{file_name}.tmp-{}", new_id("w")));
    let write_tmp = (|| -> Result<()> {
        let mut f = std::fs::File::create(&tmp)
            .with_context(|| format!("创建临时文件失败: {}", tmp.display()))?;
        f.write_all(bytes).with_context(|| "写入临时文件失败（磁盘空间不足？）".to_string())?;
        f.sync_all().with_context(|| "fsync 临时文件失败".to_string())?;
        Ok(())
    })();
    if let Err(e) = write_tmp {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("原子替换失败: {}", path.display()));
    }
    // fsync the directory so the rename itself is durable.
    #[cfg(unix)]
    {
        if let Ok(dir) = std::fs::File::open(&parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}

/// FNV-1a 64-bit checksum, hex. Used for backup-package manifests —
/// integrity check against truncation/corruption, not cryptography.
pub fn checksum_hex(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Line-level diff (LCS) between two texts, for snapshot comparison.
/// Returns (tag, line) with tag in {" ", "-", "+"}. Read-only display.
pub fn diff_lines(old: &str, new: &str) -> Vec<(char, String)> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    // Cap the DP table for very large scenes: fall back to a coarse
    // whole-text replace marker beyond this size.
    if a.len() * b.len() > 2_000_000 {
        let mut out: Vec<(char, String)> = a.iter().map(|l| ('-', l.to_string())).collect();
        out.extend(b.iter().map(|l| ('+', l.to_string())));
        return out;
    }
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if a[i] == b[j] { dp[i + 1][j + 1] + 1 }
                else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] { out.push((' ', a[i].to_string())); i += 1; j += 1; }
        else if dp[i + 1][j] >= dp[i][j + 1] { out.push(('-', a[i].to_string())); i += 1; }
        else { out.push(('+', b[j].to_string())); j += 1; }
    }
    while i < a.len() { out.push(('-', a[i].to_string())); i += 1; }
    while j < b.len() { out.push(('+', b[j].to_string())); j += 1; }
    out
}

pub fn now_secs_pub() -> i64 { now_secs() }

pub(crate) fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn new_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{prefix}-{t:x}-{n:x}")
}

pub fn slugify(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() {
            s.extend(c.to_lowercase());
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        format!("novel-{}", now_secs())
    } else {
        s
    }
}

/// Word count: each CJK character counts as one, each latin word as one.
pub fn count_words(text: &str) -> usize {
    let mut count = 0usize;
    let mut in_word = false;
    for c in text.chars() {
        if is_cjk(c) {
            count += 1;
            in_word = false;
        } else if c.is_alphanumeric() {
            if !in_word {
                count += 1;
                in_word = true;
            }
        } else {
            in_word = false;
        }
    }
    count
}

pub(crate) fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x30FF | 0xAC00..=0xD7AF)
}

/// Stable tab key encoding for pinned/recent persistence (v0.4.0):
/// `scene:<chapter_id>:<scene_id>` / `character:<id>` / `world:<id>`.
pub fn tab_key(kind: &str, chapter_id: &str, id: &str) -> String {
    if kind == "scene" { format!("scene:{chapter_id}:{id}") }
    else { format!("{kind}:{id}") }
}
pub fn parse_tab_key(key: &str) -> Option<(String, String, String)> {
    let parts: Vec<&str> = key.split(':').collect();
    match parts.as_slice() {
        ["scene", ch, sc] if !ch.is_empty() && !sc.is_empty() =>
            Some(("scene".into(), ch.to_string(), sc.to_string())),
        [kind @ ("character" | "world"), id] if !id.is_empty() =>
            Some((kind.to_string(), String::new(), id.to_string())),
        _ => None,
    }
}

/// Extract number tokens (digit runs, keeping a decimal point) in order.
pub fn extract_numbers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() || (c == '.' && cur.chars().any(|x| x.is_ascii_digit())) {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(cur.trim_end_matches('.').to_string());
            cur.clear();
        }
    }
    if !cur.is_empty() { out.push(cur.trim_end_matches('.').to_string()); }
    out.into_iter().filter(|n| !n.is_empty()).collect()
}

/// Count CJK characters (used to detect Chinese left in English body).
pub fn cjk_char_count(text: &str) -> usize {
    text.chars().filter(|c| is_cjk(*c)).count()
}

/// Count non-overlapping occurrences of `needle` in `haystack`.
pub fn count_occurrences(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() { return 0; }
    haystack.matches(needle).count()
}

/// Count alias occurrences that are not merely part of the full name
/// (e.g. alias 晚舟 inside 林晚舟 must not count as alias usage).
pub fn count_alias_occurrences(body: &str, name: &str, alias: &str) -> usize {
    let total = count_occurrences(body, alias);
    if alias.is_empty() || !name.contains(alias) { return total; }
    let inside = count_occurrences(body, name) * count_occurrences(name, alias);
    total.saturating_sub(inside)
}

/// Extract explicit `@name` / `#name` mentions. A mention runs until
/// whitespace or common CJK/Latin punctuation.
pub fn extract_mentions(body: &str, marker: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c == marker {
            let mut name = String::new();
            while let Some(&n) = chars.peek() {
                if n.is_whitespace() || "，。、；：！？,.!?;:「」『』（）()【】\"'".contains(n) { break; }
                name.push(n); chars.next();
                if name.chars().count() >= 24 { break; }
            }
            if !name.is_empty() { out.push(name); }
        }
    }
    out
}

/// Tokenize for lexical retrieval: latin words (lowercase, len>=2) and
/// CJK bigrams (plus unigrams for single-char queries).
pub fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut cjk: Vec<char> = Vec::new();
    let flush_word = |w: &mut String, out: &mut Vec<String>| {
        if w.chars().count() >= 2 { out.push(std::mem::take(w)); } else { w.clear(); }
    };
    let flush_cjk = |run: &mut Vec<char>, out: &mut Vec<String>| {
        if run.len() == 1 { out.push(run[0].to_string()); }
        for pair in run.windows(2) { out.push(pair.iter().collect()); }
        run.clear();
    };
    for c in text.chars() {
        if is_cjk(c) { flush_word(&mut word, &mut tokens); cjk.push(c); }
        else if c.is_alphanumeric() { flush_cjk(&mut cjk, &mut tokens); word.extend(c.to_lowercase()); }
        else { flush_word(&mut word, &mut tokens); flush_cjk(&mut cjk, &mut tokens); }
    }
    flush_word(&mut word, &mut tokens); flush_cjk(&mut cjk, &mut tokens);
    tokens
}

pub(crate) fn split_names(field: &str) -> Vec<String> {
    field.split(|c| matches!(c, '、' | ',' | '，' | '/' | '；' | ';' | ' '))
        .map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// Split a body into paragraphs (blank-line separated), keeping order.
pub fn split_paragraphs(body: &str) -> Vec<String> {
    body.split("\n\n")
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Align zh/en paragraphs by index. `reviewed` maps idx -> zh hash at
/// the time the translation was last confirmed; if the zh paragraph
/// changed since, the pair is `stale` (待复核). Pure, unit-tested.
pub fn align_paragraphs(
    zh: &str,
    en: &str,
    reviewed: &HashMap<usize, String>,
) -> Vec<ParaPair> {
    let zps = split_paragraphs(zh);
    let eps = split_paragraphs(en);
    let n = zps.len().max(eps.len());
    (0..n)
        .map(|idx| {
            let z = zps.get(idx).cloned().unwrap_or_default();
            let e = eps.get(idx).cloned().unwrap_or_default();
            let status = if z.is_empty() && !e.is_empty() {
                "extra-en"
            } else if !z.is_empty() && e.is_empty() {
                "untranslated"
            } else if z.is_empty() && e.is_empty() {
                "empty"
            } else if reviewed
                .get(&idx)
                .map(|h| h != &content_hash(&z))
                .unwrap_or(false)
            {
                "stale"
            } else {
                "translated"
            };
            ParaPair { idx, zh: z, en: e, status: status.into() }
        })
        .collect()
}

/// Replace paragraph `idx` in a body (for applying a per-paragraph
/// translation suggestion after Diff Review confirmation).
pub fn replace_paragraph(body: &str, idx: usize, new_para: &str) -> String {
    let mut paras = split_paragraphs(body);
    if idx < paras.len() {
        paras[idx] = new_para.trim().to_string();
    } else {
        while paras.len() < idx {
            paras.push(String::new());
        }
        paras.push(new_para.trim().to_string());
    }
    paras
        .into_iter()
        .filter(|p| !p.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Move `id` within `ids` to position `to` (clamped). Pure helper for
/// drag-reorder of scenes and tabs.
pub fn reorder_ids(ids: &[String], id: &str, to: usize) -> Vec<String> {
    let mut out: Vec<String> = ids.iter().filter(|x| *x != id).cloned().collect();
    if ids.iter().any(|x| x == id) {
        let pos = to.min(out.len());
        out.insert(pos, id.to_string());
    }
    out
}

pub fn format_time(secs: i64) -> String {
    // Minimal UTC+8 formatting without a date crate.
    let t = secs + 8 * 3600;
    let days = t.div_euclid(86400);
    let tod = t.rem_euclid(86400);
    let (h, m) = (tod / 3600, (tod % 3600) / 60);
    // civil from days (Howard Hinnant's algorithm)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}")
}

/// Inverse of `format_time` date part: "YYYY-MM-DD" -> unix secs
/// at UTC+8 midnight. None on malformed input.
pub fn parse_date_start(date: &str) -> Option<i64> {
    let mut it = date.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let mo: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) { return None; }
    // days from civil (Howard Hinnant's algorithm)
    let y_adj = if mo <= 2 { y - 1 } else { y };
    let era = y_adj.div_euclid(400);
    let yoe = y_adj - era * 400;
    let mp = if mo > 2 { mo - 3 } else { mo + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 - 8 * 3600)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::*;
    
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn word_count_mixed() {
        assert_eq!(count_words("雾港来信"), 4);
        assert_eq!(count_words("hello world"), 2);
        assert_eq!(count_words("雾 fog 港"), 3);
        assert_eq!(count_words(""), 0);
    }

    #[test]
    fn layout_config_roundtrip() {
        let root = temp_root("layout");
        let cfg = LayoutConfig { theme: "dark".into(), show_explorer: false,
            show_inspector: true, explorer_w: 260.0, inspector_w: 300.0,
            preset: "writing".into(), pinned_tabs: vec!["character:c1".into()],
            recent_tabs: vec!["world:w1".into()], ..Default::default() };
        cfg.save(&root).unwrap();
        let loaded = LayoutConfig::load(&root);
        assert_eq!(loaded.theme, "dark");
        assert!(!loaded.show_explorer);
        assert_eq!(loaded.explorer_w, 260.0);
        assert_eq!(loaded.preset, "writing");
        assert_eq!(loaded.pinned_tabs, vec!["character:c1".to_string()]);
        assert_eq!(loaded.recent_tabs, vec!["world:w1".to_string()]);
        // missing/corrupt file falls back to defaults
        let empty = temp_root("layout-empty");
        assert_eq!(LayoutConfig::load(&empty).theme, "auto");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn tab_key_roundtrip_and_old_layout_json() {
        assert_eq!(tab_key("scene", "ch1", "sc1"), "scene:ch1:sc1");
        assert_eq!(parse_tab_key("scene:ch1:sc1"),
            Some(("scene".into(), "ch1".into(), "sc1".into())));
        assert_eq!(parse_tab_key("character:c1"),
            Some(("character".into(), String::new(), "c1".into())));
        assert_eq!(parse_tab_key("bogus"), None);
        assert_eq!(parse_tab_key("scene::sc1"), None);
        // layout.json written by v0.3.0 (no pinned/recent fields) still loads
        let root = temp_root("layout-old");
        std::fs::write(root.join("layout.json"),
            r#"{"theme":"dark","show_explorer":true,"show_inspector":false,
                "explorer_w":220.0,"inspector_w":260.0,"preset":"planning"}"#).unwrap();
        let loaded = LayoutConfig::load(&root);
        assert_eq!(loaded.theme, "dark");
        assert!(loaded.pinned_tabs.is_empty());
        assert!(loaded.recent_tabs.is_empty());
        // v0.7.0 AI fields default sensibly on old layout.json
        assert!(loaded.chat_model.is_empty());
        assert!(loaded.ai_stream);
        assert_eq!(loaded.ai_timeout_secs, 300);
        assert_eq!(loaded.embed_timeout_secs, 120);
        assert_eq!(loaded.ai_context_limit, 8192);
        // v3.0.0: no texture field in old layout.json -> standard,
        // paper/lamp/sound/font preferences untouched.
        assert_eq!(crate::v3::TextureLevel::from_id(&loaded.texture),
            crate::v3::TextureLevel::Standard);
        assert_eq!(loaded.density, "");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn atomic_write_and_failure_preserves_original() {
        let root = temp_root("atomic");
        let path = root.join("sub/dir/body.md");
        atomic_write(&path, "第一版".as_bytes()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "第一版");
        atomic_write(&path, "第二版，完整替换".as_bytes()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "第二版，完整替换");
        // Failure: parent path is a file, so temp creation must fail
        // and the existing file must remain untouched.
        let blocker = root.join("blocker");
        std::fs::write(&blocker, "x").unwrap();
        let bad = blocker.join("body.md");
        assert!(atomic_write(&bad, b"nope").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "第二版，完整替换");
        // No temp files left behind in the target directory.
        let leftovers: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
