//! Check-centre ignore mechanism + configurable rules (v0.7.0,
//! category 5).
//!
//! Every issue has a stable key: rule family + sub-kind + object key
//! + content fingerprint (FNV-1a of rule/kind/object/message).
//! Feedback is persisted per project in SQLite `check_feedback`:
//!
//! - `once`（忽略一次）: suppresses this exact fingerprint for
//!   [`IGNORE_ONCE_TTL_SECS`] (24 h), then the issue is reported
//!   again. Persisted with an expiry — chosen over session-only so
//!   it survives restarts and is visible/restorable in Settings.
//! - `kind`（忽略此类）: suppresses the same rule family + object
//!   forever, whatever the message/fingerprint becomes.
//! - `false-positive`（标记误报）: suppresses this exact fingerprint
//!   forever; if the underlying content changes (new fingerprint)
//!   the issue is reported again — that is the difference from
//!   `kind`.
//!
//! Rule switches/thresholds live per project in the
//! `project_config` table (key `check_rules`, JSON) — scope: the
//! project, travelling with it; old projects without the row/table
//! get defaults via `CREATE TABLE IF NOT EXISTS` + serde defaults.

use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::{new_id, now_secs};
use anyhow::Result;
use rusqlite::params;
use serde::{Deserialize, Serialize};

/// 「忽略一次」 lifetime: 24 hours, then the issue reappears.
pub const IGNORE_ONCE_TTL_SECS: i64 = 24 * 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackKind {
    Once,
    Kind,
    FalsePositive,
}

impl FeedbackKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            FeedbackKind::Once => "once",
            FeedbackKind::Kind => "kind",
            FeedbackKind::FalsePositive => "false-positive",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "once" => Some(Self::Once),
            "kind" => Some(Self::Kind),
            "false-positive" => Some(Self::FalsePositive),
            _ => None,
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            FeedbackKind::Once => "忽略一次（24 小时）",
            FeedbackKind::Kind => "忽略此类",
            FeedbackKind::FalsePositive => "标记误报",
        }
    }
}

/// One persisted feedback row (Settings lists these; deleting a row
/// restores the issue).
#[derive(Clone, Debug, PartialEq)]
pub struct CheckFeedback {
    pub id: String,
    pub rule_id: String,
    pub object_key: String,
    pub kind: String, // once / kind / false-positive
    pub fingerprint: String,
    pub message: String,
    pub note: String,
    pub created_at: i64,
    /// 0 = never expires (kind / false-positive).
    pub expires_at: i64,
}

impl CheckFeedback {
    pub fn kind_label(&self) -> &'static str {
        FeedbackKind::parse(&self.kind).map(|k| k.label()).unwrap_or("未知")
    }
    pub fn is_active(&self, now: i64) -> bool {
        self.expires_at == 0 || now < self.expires_at
    }
}

/// Stable identity of one issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueKey {
    pub rule_id: String,
    pub kind: String,
    pub object_key: String,
    pub fingerprint: String,
}

/// Rule family for a sub-kind (legacy issues without `rule` set).
pub fn rule_of_kind(kind: &str) -> &'static str {
    match kind {
        "term" => "term",
        "en-missing" | "zh-missing" | "ratio" | "cjk-in-en" | "numbers"
        | "paragraphs" => "translation",
        "alias-collision" | "alias-mixed" | "age-mismatch"
        | "status-appears" | "pov-unknown" => "character",
        "invalid-status" | "duplicate-title" | "unknown-ref" | "stale-ref"
        | "negated-confirmed" => "world",
        "duplicate" | "same-time" | "character-two-places"
        | "label-sort-mismatch" | "unknown-character"
        | "missing-story-time" => "timeline",
        "dep-cycle" | "dep-order" => "dep",
        "missing-synopsis" => "synopsis",
        "unresolved-annotation" => "annotation",
        "untranslated-scene" => "untranslated",
        "entity-ref-stale" => "entity-ref",
        "foreshadow-open" => "foreshadow",
        "duplicate-paragraph" => "duplicate-para",
        "punctuation-anomaly" => "punctuation",
        _ => "other",
    }
}

pub fn rule_label(rule: &str) -> &'static str {
    match rule {
        "term" => "术语一致性",
        "translation" => "翻译质量",
        "character" => "人物一致性",
        "world" => "世界观冲突",
        "timeline" => "时间线冲突",
        "dep" => "情节依赖",
        "synopsis" => "场景缺摘要",
        "annotation" => "未解决批注",
        "untranslated" => "未翻译场景",
        "entity-ref" => "实体引用失效",
        "foreshadow" => "伏笔未回收",
        "duplicate-para" => "重复段落",
        "punctuation" => "标点/格式异常",
        "ai" => "AI 检查",
        _ => "其他检查",
    }
}

/// FNV-1a 64-bit content fingerprint (stable across runs/versions).
pub fn fingerprint(parts: &[&str]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for b in part.bytes().chain(std::iter::once(0u8)) {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

pub fn issue_key(issue: &CheckIssue) -> IssueKey {
    let rule_id = if issue.rule.trim().is_empty() {
        rule_of_kind(&issue.kind).to_string()
    } else {
        issue.rule.clone()
    };
    let object_key = if !issue.target_id.is_empty() {
        format!("{}:{}", issue.target_kind, issue.target_id)
    } else if !issue.scene_id.is_empty() {
        format!("scene:{}", issue.scene_id)
    } else {
        "project".to_string()
    };
    // Scene context is part of the fingerprint: the same rule+object
    // in a different scene is a different finding.
    let fp = fingerprint(&[
        &rule_id, &issue.kind, &object_key, &issue.scene_id, &issue.message,
    ]);
    IssueKey { rule_id, kind: issue.kind.clone(), object_key, fingerprint: fp }
}

/// Is this issue suppressed by any active feedback row at `now`?
pub fn is_suppressed(key: &IssueKey, feedbacks: &[CheckFeedback], now: i64) -> bool {
    feedbacks.iter().filter(|f| f.is_active(now)).any(|f| {
        match FeedbackKind::parse(&f.kind) {
            // Same rule family + same object, any fingerprint.
            Some(FeedbackKind::Kind) => {
                f.rule_id == key.rule_id && f.object_key == key.object_key
            }
            // Exact finding only (once, within TTL / false-positive).
            Some(FeedbackKind::Once) | Some(FeedbackKind::FalsePositive) => {
                f.fingerprint == key.fingerprint
            }
            None => false,
        }
    })
}

/// Drop suppressed issues (pure; `now` injected for tests).
pub fn filter_suppressed(
    issues: Vec<CheckIssue>,
    feedbacks: &[CheckFeedback],
    now: i64,
) -> Vec<CheckIssue> {
    issues.into_iter()
        .filter(|i| !is_suppressed(&issue_key(i), feedbacks, now))
        .collect()
}

// ---- conversions so every check surface shares the mechanism -------

pub fn term_issue_to_check(t: &TermIssue) -> CheckIssue {
    CheckIssue {
        rule: "term".into(),
        kind: "term".into(),
        message: format!("「{} / {}」术语「{}」英文未见「{}」",
                         t.chapter_title, t.scene_title, t.term_zh, t.term_en),
        chapter_id: String::new(),
        scene_id: t.scene_id.clone(),
        // Object = scene + term, so 忽略此类 silences this term in
        // this scene, not the term everywhere.
        target_kind: "term".into(),
        target_id: format!("{}:{}", t.scene_id, t.term_zh),
    }
}

pub fn timeline_issue_to_check(t: &TimelineIssue) -> CheckIssue {
    CheckIssue {
        rule: "timeline".into(),
        kind: t.kind.clone(),
        message: t.message.clone(),
        chapter_id: String::new(),
        scene_id: String::new(),
        target_kind: "timeline".into(),
        target_id: t.event_ids.join("+"),
    }
}

pub fn dep_issue_to_check(message: &str) -> CheckIssue {
    let kind = if message.starts_with("依赖成环") { "dep-cycle" } else { "dep-order" };
    CheckIssue {
        rule: "dep".into(),
        kind: kind.into(),
        message: message.to_string(),
        chapter_id: String::new(),
        scene_id: String::new(),
        target_kind: "scene-deps".into(),
        // The message names the scenes involved; it is the object.
        target_id: fingerprint(&[message]),
    }
}

// ---- configurable rules --------------------------------------------------

fn default_true() -> bool { true }
fn default_ratio_min() -> f64 { 0.3 }
fn default_ratio_max() -> f64 { 2.5 }
fn default_ratio_min_words() -> usize { 20 }
fn default_para_diff() -> usize { 2 }

/// Per-project check rule switches + thresholds. Every field has a
/// serde default, so a config written by an older version (or a
/// partial JSON) still loads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CheckRuleConfig {
    #[serde(default = "default_true")]
    pub term_enabled: bool,
    #[serde(default = "default_true")]
    pub translation_enabled: bool,
    #[serde(default = "default_true")]
    pub character_enabled: bool,
    #[serde(default = "default_true")]
    pub world_enabled: bool,
    #[serde(default = "default_true")]
    pub timeline_enabled: bool,
    #[serde(default = "default_true")]
    pub dep_enabled: bool,
    /// Translation word-count ratio (en words / zh chars) bounds.
    #[serde(default = "default_ratio_min")]
    pub ratio_min: f64,
    #[serde(default = "default_ratio_max")]
    pub ratio_max: f64,
    /// Ratio check only applies at/above this many Chinese chars.
    #[serde(default = "default_ratio_min_words")]
    pub ratio_min_zh_words: usize,
    /// Paragraph-count difference that counts as a problem.
    #[serde(default = "default_para_diff")]
    pub para_diff_threshold: usize,
    /// Age mentions within this many years of the profile are OK.
    #[serde(default)]
    pub age_tolerance: i64,
    /// Story-sort values within this distance count as "same time".
    #[serde(default)]
    pub timeline_time_tolerance: f64,
    /// Report Deprecated/Conflicted world entries still referenced.
    #[serde(default = "default_true")]
    pub world_stale_enabled: bool,
    // v0.9.1 R-25 workbench rules (serde defaults: old config loads)
    #[serde(default = "default_true")] pub synopsis_enabled: bool,
    #[serde(default = "default_true")] pub annotation_enabled: bool,
    #[serde(default = "default_true")] pub untranslated_enabled: bool,
    #[serde(default = "default_true")] pub entity_ref_enabled: bool,
    #[serde(default = "default_true")] pub foreshadow_enabled: bool,
    #[serde(default = "default_true")] pub duplicate_para_enabled: bool,
    #[serde(default = "default_true")] pub punctuation_enabled: bool,
    #[serde(default = "default_synopsis_min")] pub synopsis_min_words: usize,
    #[serde(default = "default_untranslated_min")] pub untranslated_min_words: usize,
    #[serde(default = "default_dup_min")] pub duplicate_min_chars: usize,
    #[serde(default = "default_punct_min")] pub punctuation_min_issues: usize,
    /// rule id -> info/warning/error override
    #[serde(default)]
    pub severity_overrides: std::collections::HashMap<String, String>,
}
fn default_synopsis_min() -> usize { 50 }
fn default_untranslated_min() -> usize { 20 }
fn default_dup_min() -> usize { 30 }
fn default_punct_min() -> usize { 1 }

impl Default for CheckRuleConfig {
    fn default() -> Self {
        Self {
            term_enabled: true,
            translation_enabled: true,
            character_enabled: true,
            world_enabled: true,
            timeline_enabled: true,
            dep_enabled: true,
            ratio_min: default_ratio_min(),
            ratio_max: default_ratio_max(),
            ratio_min_zh_words: default_ratio_min_words(),
            para_diff_threshold: default_para_diff(),
            age_tolerance: 0,
            timeline_time_tolerance: 0.0,
            world_stale_enabled: true,
            synopsis_enabled: true, annotation_enabled: true,
            untranslated_enabled: true, entity_ref_enabled: true,
            foreshadow_enabled: true, duplicate_para_enabled: true,
            punctuation_enabled: true,
            synopsis_min_words: default_synopsis_min(),
            untranslated_min_words: default_untranslated_min(),
            duplicate_min_chars: default_dup_min(),
            punctuation_min_issues: default_punct_min(),
            severity_overrides: std::collections::HashMap::new(),
        }
    }
}

impl CheckRuleConfig {
    /// Clamp nonsense values (inverted ratio bounds, negatives) into
    /// a usable config instead of breaking the checks.
    pub fn sanitize(&mut self) {
        if !self.ratio_min.is_finite() || self.ratio_min < 0.0 {
            self.ratio_min = default_ratio_min();
        }
        if !self.ratio_max.is_finite() || self.ratio_max <= self.ratio_min {
            self.ratio_max = (self.ratio_min + 0.1).max(default_ratio_max());
        }
        self.ratio_min_zh_words = self.ratio_min_zh_words.clamp(1, 100_000);
        self.para_diff_threshold = self.para_diff_threshold.clamp(1, 1000);
        self.age_tolerance = self.age_tolerance.clamp(0, 150);
        if !self.timeline_time_tolerance.is_finite()
            || self.timeline_time_tolerance < 0.0
        {
            self.timeline_time_tolerance = 0.0;
        }
        self.synopsis_min_words = self.synopsis_min_words.clamp(0, 100_000);
        self.untranslated_min_words = self.untranslated_min_words.clamp(0, 100_000);
        self.duplicate_min_chars = self.duplicate_min_chars.clamp(5, 10_000);
        self.punctuation_min_issues = self.punctuation_min_issues.clamp(1, 100);
        self.severity_overrides.retain(|_, v|
            matches!(v.as_str(), "info" | "warning" | "error"));
    }

    pub fn from_json_or_default(json: &str) -> Self {
        let mut cfg: Self = serde_json::from_str(json).unwrap_or_default();
        cfg.sanitize();
        cfg
    }

    pub fn rule_enabled(&self, rule: &str) -> bool {
        match rule {
            "term" => self.term_enabled,
            "translation" => self.translation_enabled,
            "character" => self.character_enabled,
            "world" => self.world_enabled,
            "timeline" => self.timeline_enabled,
            "dep" => self.dep_enabled,
            "synopsis" => self.synopsis_enabled,
            "annotation" => self.annotation_enabled,
            "untranslated" => self.untranslated_enabled,
            "entity-ref" => self.entity_ref_enabled,
            "foreshadow" => self.foreshadow_enabled,
            "duplicate-para" => self.duplicate_para_enabled,
            "punctuation" => self.punctuation_enabled,
            _ => true,
        }
    }
}

// ---- persistence (Project) ------------------------------------------------

impl Project {
    pub fn check_feedbacks(&self) -> Vec<CheckFeedback> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, rule_id, object_key, kind, fingerprint, message,
                    note, created_at, expires_at
             FROM check_feedback ORDER BY created_at DESC",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(), // pre-v0.7 table not yet created
        };
        let rows = stmt.query_map([], |r| {
            Ok(CheckFeedback {
                id: r.get(0)?,
                rule_id: r.get(1)?,
                object_key: r.get(2)?,
                kind: r.get(3)?,
                fingerprint: r.get(4)?,
                message: r.get(5)?,
                note: r.get(6)?,
                created_at: r.get(7)?,
                expires_at: r.get(8)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Persist feedback for an issue. Re-adding the same
    /// kind+fingerprint replaces the old row (refreshes expiry).
    pub fn add_check_feedback(
        &mut self,
        issue: &CheckIssue,
        kind: FeedbackKind,
        note: &str,
        now: i64,
    ) -> Result<CheckFeedback> {
        self.ensure_writable("保存检查忽略/误报反馈")?;
        let key = issue_key(issue);
        let expires_at = match kind {
            FeedbackKind::Once => now + IGNORE_ONCE_TTL_SECS,
            _ => 0,
        };
        self.conn.execute(
            "DELETE FROM check_feedback WHERE kind=?1 AND fingerprint=?2",
            params![kind.as_str(), key.fingerprint],
        )?;
        let fb = CheckFeedback {
            id: new_id("fb"),
            rule_id: key.rule_id,
            object_key: key.object_key,
            kind: kind.as_str().to_string(),
            fingerprint: key.fingerprint,
            message: issue.message.clone(),
            note: note.trim().to_string(),
            created_at: now,
            expires_at,
        };
        self.conn.execute(
            "INSERT INTO check_feedback
             (id, rule_id, object_key, kind, fingerprint, message, note,
              created_at, expires_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![fb.id, fb.rule_id, fb.object_key, fb.kind, fb.fingerprint,
                    fb.message, fb.note, fb.created_at, fb.expires_at],
        )?;
        Ok(fb)
    }

    /// Restore an ignored issue by deleting its feedback row.
    pub fn delete_check_feedback(&mut self, id: &str) -> Result<bool> {
        self.ensure_writable("取消检查忽略")?;
        let n = self.conn.execute(
            "DELETE FROM check_feedback WHERE id=?1", params![id])?;
        Ok(n > 0)
    }

    pub fn clear_check_feedback(&mut self) -> Result<usize> {
        self.ensure_writable("清空检查反馈")?;
        Ok(self.conn.execute("DELETE FROM check_feedback", [])?)
    }

    /// Issues with ignored ones removed (what the UI shows).
    pub fn visible_issues(&self, issues: Vec<CheckIssue>) -> Vec<CheckIssue> {
        filter_suppressed(issues, &self.check_feedbacks(), now_secs())
    }

    /// This project's rule config (defaults when never saved).
    pub fn check_rule_config(&self) -> CheckRuleConfig {
        let json: Option<String> = self.conn
            .query_row(
                "SELECT value FROM project_config WHERE key='check_rules'",
                [],
                |r| r.get(0),
            )
            .ok();
        match json {
            Some(j) => CheckRuleConfig::from_json_or_default(&j),
            None => CheckRuleConfig::default(),
        }
    }

    pub fn save_check_rule_config(&mut self, cfg: &CheckRuleConfig) -> Result<()> {
        self.ensure_writable("保存检查规则配置")?;
        let mut cfg = cfg.clone();
        cfg.sanitize();
        self.conn.execute(
            "INSERT INTO project_config(key, value) VALUES('check_rules', ?1)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![serde_json::to_string(&cfg)?],
        )?;
        Ok(())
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

    fn issue(message: &str) -> CheckIssue {
        CheckIssue {
            rule: "character".into(),
            kind: "age-mismatch".into(),
            message: message.into(),
            scene_id: "sc1".into(),
            target_kind: "character".into(),
            target_id: "char1".into(),
            ..Default::default()
        }
    }

    #[test]
    fn stable_key_and_rule_derivation() {
        let a = issue("正文称林晚舟31岁");
        let b = issue("正文称林晚舟31岁");
        assert_eq!(issue_key(&a), issue_key(&b), "same content, same key");
        assert_eq!(issue_key(&a).object_key, "character:char1");
        // changed content -> different fingerprint, same object
        let c = issue("正文称林晚舟32岁");
        assert_ne!(issue_key(&a).fingerprint, issue_key(&c).fingerprint);
        assert_eq!(issue_key(&a).object_key, issue_key(&c).object_key);
        // legacy issue without rule derives family from kind
        let mut legacy = issue("x");
        legacy.rule = String::new();
        assert_eq!(issue_key(&legacy).rule_id, "character");
        assert_eq!(rule_of_kind("ratio"), "translation");
        assert_eq!(rule_of_kind("same-time"), "timeline");
    }

    #[test]
    fn ignore_kinds_semantics_differ() {
        let now = 1_000_000;
        let a = issue("正文称林晚舟31岁");
        let changed = issue("正文称林晚舟32岁"); // same rule+object
        let other_obj = CheckIssue { target_id: "char2".into(), ..a.clone() };
        let fb = |kind: FeedbackKind, expires: i64| CheckFeedback {
            id: "fb1".into(),
            rule_id: "character".into(),
            object_key: "character:char1".into(),
            kind: kind.as_str().into(),
            fingerprint: issue_key(&a).fingerprint,
            message: a.message.clone(),
            note: String::new(),
            created_at: now,
            expires_at: expires,
        };
        // 忽略此类: suppresses changed content too, not other objects
        let fbs = vec![fb(FeedbackKind::Kind, 0)];
        assert!(is_suppressed(&issue_key(&a), &fbs, now));
        assert!(is_suppressed(&issue_key(&changed), &fbs, now));
        assert!(!is_suppressed(&issue_key(&other_obj), &fbs, now));
        // 误报: exact fingerprint forever; changed content re-reported
        let fbs = vec![fb(FeedbackKind::FalsePositive, 0)];
        assert!(is_suppressed(&issue_key(&a), &fbs, now + 10 * 365 * 86400));
        assert!(!is_suppressed(&issue_key(&changed), &fbs, now));
        // 忽略一次: exact fingerprint until expiry, then re-reported
        let fbs = vec![fb(FeedbackKind::Once, now + IGNORE_ONCE_TTL_SECS)];
        assert!(is_suppressed(&issue_key(&a), &fbs, now + 3600));
        assert!(!is_suppressed(&issue_key(&a), &fbs, now + IGNORE_ONCE_TTL_SECS + 1));
        assert!(!is_suppressed(&issue_key(&changed), &fbs, now));
        // filter_suppressed keeps unsuppressed issues
        let kept = filter_suppressed(vec![a.clone(), other_obj], &fbs, now);
        assert_eq!(kept.len(), 1);
    }

    #[test]
    fn feedback_persists_and_restores() {
        let root = temp_root("check-feedback");
        let mut p = Project::create(&root, "忽略测试", "", "中文", 0).unwrap();
        let a = issue("正文称林晚舟31岁");
        let now = 2_000_000;
        let fb = p.add_check_feedback(&a, FeedbackKind::Kind, "已知", now).unwrap();
        assert_eq!(fb.note, "已知");
        assert_eq!(p.check_feedbacks().len(), 1);
        assert!(filter_suppressed(vec![a.clone()], &p.check_feedbacks(), now).is_empty());
        // survives reopen (SQLite)
        let dir = p.dir.clone();
        drop(p);
        let mut p = Project::open(&dir).unwrap();
        assert_eq!(p.check_feedbacks().len(), 1);
        // restore: delete feedback -> issue reported again
        assert!(p.delete_check_feedback(&fb.id).unwrap());
        assert_eq!(filter_suppressed(vec![a.clone()], &p.check_feedbacks(), now).len(), 1);
        // once-feedback carries an expiry; re-adding refreshes one row
        let fb1 = p.add_check_feedback(&a, FeedbackKind::Once, "", now).unwrap();
        assert_eq!(fb1.expires_at, now + IGNORE_ONCE_TTL_SECS);
        let _ = p.add_check_feedback(&a, FeedbackKind::Once, "", now + 100).unwrap();
        assert_eq!(p.check_feedbacks().len(), 1);
        assert_eq!(p.check_feedbacks()[0].expires_at, now + 100 + IGNORE_ONCE_TTL_SECS);
        assert_eq!(p.clear_check_feedback().unwrap(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn old_project_without_new_tables_opens() {
        let root = temp_root("check-old-project");
        let p = Project::create(&root, "旧项目", "", "中文", 0).unwrap();
        let dir = p.dir.clone();
        drop(p);
        // Simulate a pre-v0.7 database: drop the new tables entirely.
        let conn = rusqlite::Connection::open(dir.join("project.db")).unwrap();
        conn.execute_batch(
            "DROP TABLE check_feedback; DROP TABLE project_config;",
        ).unwrap();
        drop(conn);
        let p = Project::open(&dir).unwrap(); // IF NOT EXISTS recreates
        assert!(p.check_feedbacks().is_empty());
        assert_eq!(p.check_rule_config(), CheckRuleConfig::default());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rule_config_defaults_partial_json_and_sanitize() {
        // old/partial config: missing fields take defaults
        let cfg = CheckRuleConfig::from_json_or_default(
            r#"{"term_enabled": false, "ratio_min": 0.5}"#);
        assert!(!cfg.term_enabled);
        assert!(cfg.translation_enabled);
        assert_eq!(cfg.ratio_min, 0.5);
        assert_eq!(cfg.ratio_max, 2.5);
        // corrupt JSON -> defaults, never a crash
        assert_eq!(CheckRuleConfig::from_json_or_default("not json"),
                   CheckRuleConfig::default());
        // inverted bounds are sanitized
        let cfg = CheckRuleConfig::from_json_or_default(
            r#"{"ratio_min": 3.0, "ratio_max": 1.0, "age_tolerance": -5}"#);
        assert!(cfg.ratio_max > cfg.ratio_min);
        assert_eq!(cfg.age_tolerance, 0);
        assert_eq!(cfg.rule_enabled("term"), cfg.term_enabled);
        assert!(cfg.rule_enabled("unknown-rule"));
    }

    #[test]
    fn rule_config_persists_per_project() {
        let root = temp_root("check-config");
        let mut p = Project::create(&root, "规则配置", "", "中文", 0).unwrap();
        let mut cfg = CheckRuleConfig::default();
        cfg.term_enabled = false;
        cfg.ratio_max = 1.8;
        p.save_check_rule_config(&cfg).unwrap();
        let dir = p.dir.clone();
        drop(p);
        let p = Project::open(&dir).unwrap();
        let loaded = p.check_rule_config();
        assert!(!loaded.term_enabled);
        assert_eq!(loaded.ratio_max, 1.8);
        let _ = std::fs::remove_dir_all(&root);
    }
}
