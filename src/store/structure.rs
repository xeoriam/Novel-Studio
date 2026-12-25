//! Structure skeleton (v0.8.0 upper half: R-01 Binder, R-02
//! Collections, R-03 metadata + bulk edit, R-07 Outliner data).
//!
//! Markdown files stay the manuscript source of truth; everything
//! here is an organisation layer over existing entities (stable ids
//! never change, scene bodies are never moved on disk). All write
//! paths go through [`Project::ensure_writable`] so a read-only
//! second instance (R-31) cannot mutate structure either.
//!
//! Schema migration is backup-first: `Project::open_internal` calls
//! [`schema_needs_upgrade`] before any DDL and, when an existing
//! database needs new tables/columns, snapshots it with
//! `VACUUM INTO backups/pre-migration-*.db` before
//! [`migrate_structure`] runs. The backup is a plain SQLite file:
//! copying it back over `project.db` (app closed) rolls the project
//! back to the pre-migration schema with all data intact.

use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::{Context, Result};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Binder top-level groups, in display order: (key, label).
pub const BINDER_GROUPS: [(&str, &str); 7] = [
    ("manuscript", "Manuscript 手稿"),
    ("research", "Research 研究资料"),
    ("characters", "Characters 人物"),
    ("worldbuilding", "Worldbuilding 世界观"),
    ("plot", "Plot 情节"),
    ("timeline", "Timeline 时间线"),
    ("trash", "Trash 回收站"),
];

pub fn binder_group_label(key: &str) -> &'static str {
    BINDER_GROUPS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, l)| *l)
        .unwrap_or("Binder")
}

/// Default scene status list (project-configurable, R-03).
pub const DEFAULT_STATUSES: [&str; 4] = ["Idea", "Draft", "Revised", "Final"];

/// Label colour palette offered in the UI (hex, stored verbatim).
pub const LABEL_COLORS: [&str; 8] = [
    "#e5534b", "#e0a458", "#4cc38a", "#5b9bd5", "#9288e8", "#e879a6", "#8a8f98", "",
];

#[derive(Clone, Debug, Default)]
pub struct BinderFolder {
    pub id: String,
    pub group: String,
    pub parent_id: String, // "" = group root
    pub title: String,
    pub sort: i64,
    pub collapsed: bool,
}

/// One row of the unified Binder tree (entity side; folders are
/// separate). `kind`: chapter/scene/character/world/event/term/
/// research/knowledge/plot_scene/plot_dep/trash.
#[derive(Clone, Debug, Default)]
pub struct BinderEntry {
    pub kind: String,
    pub id: String,
    pub group: String,
    pub title: String,
    pub subtitle: String,
    pub status: String,
    pub label: String,
    pub label_color: String,
    pub words: Option<usize>,
    pub child_count: Option<usize>,
    pub chapter_id: String, // scene / plot_scene only
    pub folder_id: String,  // "" = group root (scene: "" = under chapter)
    pub sort: i64,
    pub icon: String,
}

impl BinderEntry {
    /// Stable multi-select key (unit-separator joined; research ids
    /// are relative paths and may contain ':' or '/').
    pub fn key(&self) -> String {
        format!("{}\u{1f}{}\u{1f}{}", self.kind, self.id, self.group)
    }
}

pub fn parse_binder_key(key: &str) -> Option<(String, String, String)> {
    let parts: Vec<&str> = key.split('\u{1f}').collect();
    match parts.as_slice() {
        [kind, id, group] => Some((kind.to_string(), id.to_string(), group.to_string())),
        _ => None,
    }
}

/// Entity metadata (R-03). Scene rows carry the full set; other
/// kinds reuse status/label/label_color (+ custom fields).
#[derive(Clone, Debug)]
pub struct EntityMeta {
    pub kind: String,
    pub id: String,
    pub synopsis: String,
    pub status: String,
    pub label: String,
    pub label_color: String,
    pub pov: String,
    pub location: String,
    pub conflict: String,
    pub timeline_event_id: String,
    pub characters_present: String, // comma-separated names (explicit)
    pub target_words: i64,
    pub completion_manual: i64, // -1 = derive from words/target
    pub notes: String,
    pub compile_include: bool,
}

impl Default for EntityMeta {
    fn default() -> Self {
        Self {
            kind: String::new(),
            id: String::new(),
            synopsis: String::new(),
            status: String::new(),
            label: String::new(),
            label_color: String::new(),
            pov: String::new(),
            location: String::new(),
            conflict: String::new(),
            timeline_event_id: String::new(),
            characters_present: String::new(),
            target_words: 0,
            completion_manual: -1,
            notes: String::new(),
            compile_include: true,
        }
    }
}

/// Completion percent: manual value wins; otherwise words/target
/// (target 0 = unknown -> 0 unless manually set).
pub fn completion_percent(words: usize, target_words: i64, manual: i64) -> i64 {
    if manual >= 0 {
        return manual.min(100);
    }
    if target_words > 0 {
        ((words as i64 * 100) / target_words).min(100)
    } else {
        0
    }
}

/// One smart-collection condition (AND-combined). Fields:
/// status/pov/label/location/kind/title/character/timeline
/// (text), word_count/completion/check_issues (numeric),
/// updated_within_days (numeric days), has_annotation (bool).
/// Ops: eq/ne/contains/not_contains/gt/gte/lt/lte/between/
/// within_days/is_true/is_false.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SmartCondition {
    pub field: String,
    pub op: String,
    pub value: String,
}

pub const SMART_FIELDS: [(&str, &str); 13] = [
    ("status", "状态"),
    ("pov", "POV"),
    ("label", "标签"),
    ("location", "地点"),
    ("kind", "类型"),
    ("title", "标题"),
    ("character", "出场人物"),
    ("timeline", "时间线事件"),
    ("word_count", "字数"),
    ("completion", "完成度%"),
    ("updated_within_days", "修改日期（天内）"),
    ("has_annotation", "有批注"),
    ("check_issues", "检查问题数"),
];

pub const SMART_OPS: [(&str, &str); 12] = [
    ("eq", "等于"),
    ("ne", "不等于"),
    ("contains", "包含"),
    ("not_contains", "不包含"),
    ("gt", "大于"),
    ("gte", "≥"),
    ("lt", "小于"),
    ("lte", "≤"),
    ("between", "区间 a-b"),
    ("within_days", "天内"),
    ("is_true", "是"),
    ("is_false", "否"),
];

#[derive(Clone, Debug, Default)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub kind: String, // manual / smart
    pub conditions: Vec<SmartCondition>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct CollectionItem {
    pub kind: String, // scene / character / world
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub chapter_id: String,
    pub sort: i64,
}

#[derive(Clone, Debug, Default)]
pub struct CustomFieldDef {
    pub id: String,
    pub name: String,
    pub field_type: String, // text / number / date / select / multi
    pub options: Vec<String>,
    pub applies_to: String, // scene/character/world/event/term/all
    pub sort: i64,
}

pub const CUSTOM_FIELD_TYPES: [(&str, &str); 5] = [
    ("text", "文本"),
    ("number", "数字"),
    ("date", "日期"),
    ("select", "下拉"),
    ("multi", "多选"),
];

/// Validate a custom-field value against its definition. Empty is
/// always allowed (field simply unset).
pub fn validate_custom_value(def: &CustomFieldDef, value: &str) -> Result<()> {
    let v = value.trim();
    if v.is_empty() {
        return Ok(());
    }
    match def.field_type.as_str() {
        "number" => {
            v.parse::<f64>()
                .map_err(|_| anyhow::anyhow!("字段「{}」需要数字，收到「{v}」", def.name))?;
        }
        "date" => {
            anyhow::ensure!(
                valid_date(v),
                "字段「{}」需要 YYYY-MM-DD 日期，收到「{v}」",
                def.name
            );
        }
        "select" => {
            anyhow::ensure!(
                def.options.iter().any(|o| o == v),
                "字段「{}」的值「{v}」不在选项 [{}] 中",
                def.name,
                def.options.join("、")
            );
        }
        "multi" => {
            for part in split_name_list(v) {
                anyhow::ensure!(
                    def.options.iter().any(|o| o == &part),
                    "字段「{}」的值「{part}」不在选项 [{}] 中",
                    def.name,
                    def.options.join("、")
                );
            }
        }
        _ => {}
    }
    Ok(())
}

fn valid_date(v: &str) -> bool {
    let parts: Vec<&str> = v.split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return false;
    }
    let (Ok(y), Ok(m), Ok(d)) = (
        parts[0].parse::<i64>(),
        parts[1].parse::<u32>(),
        parts[2].parse::<u32>(),
    ) else {
        return false;
    };
    if !(1..=12).contains(&m) || d == 0 {
        return false;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let dim = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    d <= dim[(m - 1) as usize]
}

/// Split a comma/、-separated name list.
pub fn split_name_list(s: &str) -> Vec<String> {
    s.split([',', '，', '、', ';', '；'])
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect()
}

/// Bulk metadata change (R-03): only `Some` fields are applied.
#[derive(Clone, Debug, Default)]
pub struct BulkChange {
    pub status: Option<String>,
    pub label: Option<String>,
    pub label_color: Option<String>,
    pub pov: Option<String>,
    pub compile_include: Option<bool>,
}

impl BulkChange {
    pub fn is_empty(&self) -> bool {
        self.status.is_none()
            && self.label.is_none()
            && self.label_color.is_none()
            && self.pov.is_none()
            && self.compile_include.is_none()
    }
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(v) = &self.status { parts.push(format!("状态={v}")); }
        if let Some(v) = &self.label { parts.push(format!("标签={v}")); }
        if let Some(v) = &self.label_color { parts.push(format!("标签色={v}")); }
        if let Some(v) = &self.pov { parts.push(format!("POV={v}")); }
        if let Some(v) = self.compile_include {
            parts.push(if v { "编译包含".into() } else { "编译排除".into() });
        }
        parts.join("，")
    }
}

/// One Outliner table row (chapter or scene, R-07).
#[derive(Clone, Debug, Default)]
pub struct OutlinerRow {
    pub kind: String, // chapter / scene
    pub id: String,
    pub chapter_id: String,
    pub chapter_title: String,
    pub title: String,
    pub status: String,
    pub label: String,
    pub label_color: String,
    pub pov: String,
    pub location: String,
    pub timeline: String,
    pub characters: String,
    pub words: usize,
    pub target_words: i64,
    pub completion: i64,
    pub updated_at: i64,
    pub compile_include: bool,
    pub check_issues: usize,
}

/// Outliner columns: (key, header, default width px).
pub const OUTLINER_COLUMNS: [(&str, &str, f32); 14] = [
    ("title", "标题", 200.0),
    ("kind", "类型", 56.0),
    ("status", "状态", 84.0),
    ("label", "标签", 84.0),
    ("pov", "POV", 96.0),
    ("location", "地点", 96.0),
    ("timeline", "时间线", 110.0),
    ("characters", "出场人物", 130.0),
    ("words", "字数", 64.0),
    ("target_words", "目标字数", 76.0),
    ("completion", "完成度", 70.0),
    ("updated_at", "修改时间", 130.0),
    ("compile_include", "编译包含", 70.0),
    ("check_issues", "检查问题", 70.0),
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OutlinerQuery {
    pub sort_col: String, // "" / manuscript = book order
    pub sort_desc: bool,
    pub filter_status: String,
    pub filter_pov: String,
    pub filter_label: String,
    pub filter_kind: String, // "" / chapter / scene
    pub filter_text: String,
    pub group_by: String, // "" / chapter / status / pov / label
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OutlinerConfig {
    pub hidden_cols: Vec<String>,
    pub col_widths: HashMap<String, f32>,
    pub query: OutlinerQuery,
}

impl OutlinerRow {
    pub fn cell(&self, col: &str) -> String {
        match col {
            "title" => self.title.clone(),
            "kind" => if self.kind == "chapter" { "章".into() } else { "场景".into() },
            "status" => self.status.clone(),
            "label" => self.label.clone(),
            "pov" => self.pov.clone(),
            "location" => self.location.clone(),
            "timeline" => self.timeline.clone(),
            "characters" => self.characters.clone(),
            "words" => self.words.to_string(),
            "target_words" => if self.target_words > 0 { self.target_words.to_string() } else { String::new() },
            "completion" => format!("{}%", self.completion),
            "updated_at" => format_time(self.updated_at),
            "compile_include" => if self.compile_include { "✓".into() } else { "—".into() },
            "check_issues" => self.check_issues.to_string(),
            _ => String::new(),
        }
    }
    pub fn group_key(&self, group_by: &str) -> String {
        let v = match group_by {
            "chapter" => self.chapter_title.clone(),
            "status" => self.status.clone(),
            "pov" => self.pov.clone(),
            "label" => self.label.clone(),
            _ => String::new(),
        };
        if v.trim().is_empty() { "（未设置）".into() } else { v }
    }
}

/// Filter + sort Outliner rows (pure; grouping is presentation).
pub fn apply_outliner_query(rows: &[OutlinerRow], q: &OutlinerQuery) -> Vec<OutlinerRow> {
    let mut out: Vec<OutlinerRow> = rows
        .iter()
        .filter(|r| {
            (q.filter_kind.is_empty() || r.kind == q.filter_kind)
                && (q.filter_status.is_empty() || r.status == q.filter_status)
                && (q.filter_pov.is_empty() || r.pov == q.filter_pov)
                && (q.filter_label.is_empty() || r.label == q.filter_label)
                && (q.filter_text.is_empty()
                    || r.title.contains(&q.filter_text)
                    || r.characters.contains(&q.filter_text)
                    || r.location.contains(&q.filter_text))
        })
        .cloned()
        .collect();
    if !q.sort_col.is_empty() && q.sort_col != "manuscript" {
        let col = q.sort_col.clone();
        out.sort_by(|a, b| {
            let ord = match col.as_str() {
                "words" => a.words.cmp(&b.words),
                "target_words" => a.target_words.cmp(&b.target_words),
                "completion" => a.completion.cmp(&b.completion),
                "updated_at" => a.updated_at.cmp(&b.updated_at),
                "check_issues" => a.check_issues.cmp(&b.check_issues),
                "compile_include" => a.compile_include.cmp(&b.compile_include),
                _ => a.cell(&col).cmp(&b.cell(&col)),
            };
            if q.sort_desc { ord.reverse() } else { ord }
        });
    }
    out
}

// ---- schema migration (backup-first; see module docs) ----

const REQUIRED_TABLES: [&str; 63] = [
    "chapters", "scenes", "characters", "world_entries", "timeline_events", "terms",
    "relations", "scene_versions", "activity", "scene_deps", "world_links",
    "annotations", "para_state", "trash", "embeddings", "ai_history",
    "check_feedback", "project_config", "index_state",
    // v0.8.0 structure tables
    "binder_folders", "binder_items", "binder_state", "collections",
    "collection_items", "custom_field_defs", "custom_field_values", "bulk_undo_log",
    // v0.8.1 writing-flow tables (R-17/R-35 notes + bookmarks, R-06 freeform)
    "entity_notes", "bookmarks", "corkboard_pos",
    // v0.9.1 editing depth (R-14/15/18/25/27-30)
    "revision_rounds", "revision_ops", "annotation_replies", "footnotes",
    "writing_goals", "writing_events", "replace_ops", "check_runs",
    "ai_candidates", "prompt_experiments", "ai_eval_runs", "style_cards",
    "ai_segments", "foreshadow_marks",
    // v0.9.2 supplement round (R-04/09/10/24/32)
    "research_items", "research_bookmarks", "beats", "beat_links",
    "beat_scenes", "structure_ops", "entity_ext", "map_hotspots",
    "milestones", "milestone_items",
    // v1.0 professional round (R-11/R-22/R-26/R-40)
    "timelines", "timeline_groups", "timeline_event_links",
    "screenplay_elements", "screenplay_scenes", "project_languages",
    "translation_state", "term_translations", "update_log",
];

const REQUIRED_COLUMNS: [(&str, &str, &str); 44] = [
    ("scenes", "synopsis", "TEXT NOT NULL DEFAULT ''"),
    ("scenes", "label", "TEXT NOT NULL DEFAULT ''"),
    ("scenes", "label_color", "TEXT NOT NULL DEFAULT ''"),
    ("scenes", "target_words", "INTEGER NOT NULL DEFAULT 0"),
    ("scenes", "completion", "INTEGER NOT NULL DEFAULT -1"),
    ("scenes", "notes", "TEXT NOT NULL DEFAULT ''"),
    ("scenes", "compile_include", "INTEGER NOT NULL DEFAULT 1"),
    ("scenes", "timeline_event_id", "TEXT NOT NULL DEFAULT ''"),
    ("scenes", "characters_present", "TEXT NOT NULL DEFAULT ''"),
    ("chapters", "label", "TEXT NOT NULL DEFAULT ''"),
    ("chapters", "label_color", "TEXT NOT NULL DEFAULT ''"),
    ("characters", "label", "TEXT NOT NULL DEFAULT ''"),
    ("characters", "label_color", "TEXT NOT NULL DEFAULT ''"),
    ("world_entries", "label", "TEXT NOT NULL DEFAULT ''"),
    ("world_entries", "label_color", "TEXT NOT NULL DEFAULT ''"),
    ("timeline_events", "label", "TEXT NOT NULL DEFAULT ''"),
    ("timeline_events", "label_color", "TEXT NOT NULL DEFAULT ''"),
    ("timeline_events", "status", "TEXT NOT NULL DEFAULT ''"),
    ("terms", "label", "TEXT NOT NULL DEFAULT ''"),
    ("terms", "label_color", "TEXT NOT NULL DEFAULT ''"),
    ("terms", "status", "TEXT NOT NULL DEFAULT ''"),
    ("chapters", "synopsis", "TEXT NOT NULL DEFAULT ''"),
    ("characters", "synopsis", "TEXT NOT NULL DEFAULT ''"),
    ("world_entries", "synopsis", "TEXT NOT NULL DEFAULT ''"),
    // v0.9.1 R-14 annotation threads/status/anchor hash
    ("annotations", "status", "TEXT NOT NULL DEFAULT 'open'"),
    ("annotations", "author", "TEXT NOT NULL DEFAULT ''"),
    ("annotations", "anchor_hash", "TEXT NOT NULL DEFAULT ''"),
    ("chapters", "target_words", "INTEGER NOT NULL DEFAULT 0"),
    // v0.9.2 supplement round (R-24 relation meta, R-32 snapshot meta)
    ("relations", "strength", "INTEGER NOT NULL DEFAULT 3"),
    ("relations", "direction", "TEXT NOT NULL DEFAULT '双向'"),
    ("scene_versions", "name", "TEXT NOT NULL DEFAULT ''"),
    ("scene_versions", "tags", "TEXT NOT NULL DEFAULT ''"),
    ("scene_versions", "trigger_kind", "TEXT NOT NULL DEFAULT ''"),
    // v1.0 R-11 multi-timeline / relative time
    ("timeline_events", "timeline_id", "TEXT NOT NULL DEFAULT ''"),
    ("timeline_events", "group_id", "TEXT NOT NULL DEFAULT ''"),
    ("timeline_events", "relative_label", "TEXT NOT NULL DEFAULT ''"),
    ("timeline_events", "relative_days", "REAL NOT NULL DEFAULT 0"),
    ("timeline_events", "time_mode", "TEXT NOT NULL DEFAULT 'absolute'"),
    // v1.0 R-26 glossary extension
    ("terms", "aliases", "TEXT NOT NULL DEFAULT ''"),
    ("terms", "pos", "TEXT NOT NULL DEFAULT ''"),
    ("terms", "case_rule", "TEXT NOT NULL DEFAULT ''"),
    ("terms", "plural_rule", "TEXT NOT NULL DEFAULT ''"),
    ("terms", "forbidden", "TEXT NOT NULL DEFAULT ''"),
    ("terms", "example", "TEXT NOT NULL DEFAULT ''"),
];

/// v1.0 R-40: data schema version written to project_config.
/// `MIN_COMPATIBLE_SCHEMA` is the oldest schema this build opens
/// read-write (all historical schemas migrate forward); a database
/// stamped with a NEWER schema than `SCHEMA_VERSION` (downgrade)
/// opens read-only with an explicit notice, never silently writes.
pub const SCHEMA_VERSION: u32 = 10;
pub const MIN_COMPATIBLE_SCHEMA: u32 = 1;

/// Stored schema version of an existing database (0 = pre-v1.0,
/// unstamped). Read-only probe; never writes.
pub(crate) fn stored_schema_version(conn: &Connection) -> u32 {
    conn.query_row(
        "SELECT value FROM project_config WHERE key='schema_version'",
        [], |r| r.get::<_, String>(0))
        .ok().and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn table_names(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table'")
        .context("读取数据库表结构失败（数据库可能已损坏，未做任何修改）")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.flatten().collect())
}

fn column_names(conn: &Connection, table: &str) -> Vec<String> {
    let Ok(mut stmt) = conn.prepare(&format!("PRAGMA table_info({table})")) else {
        return Vec::new();
    };
    match stmt.query_map([], |r| r.get::<_, String>(1)) {
        Ok(it) => it.flatten().collect(),
        Err(_) => Vec::new(),
    }
}

/// True when an existing database is missing tables/columns the
/// current schema needs. A brand-new empty database returns false
/// (nothing to back up; plain creation is not a migration).
pub(crate) fn schema_needs_upgrade(conn: &Connection) -> Result<bool> {
    let tables = table_names(conn)?;
    if tables.is_empty() {
        return Ok(false);
    }
    if REQUIRED_TABLES.iter().any(|t| !tables.iter().any(|x| x == t)) {
        return Ok(true);
    }
    for (table, col, _) in REQUIRED_COLUMNS {
        if !column_names(conn, table).iter().any(|c| c == col) {
            return Ok(true);
        }
    }
    // v1.0: an unstamped / older-stamped database gets a
    // pre-migration backup before the version stamp is written.
    if stored_schema_version(conn) < SCHEMA_VERSION {
        return Ok(true);
    }
    Ok(false)
}

/// Create v0.8.0 structure tables + metadata columns (idempotent).
/// Must only run after the pre-migration backup (open_internal
/// guarantees the order).
pub(crate) fn migrate_structure(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS binder_folders(
            id TEXT PRIMARY KEY, group_key TEXT NOT NULL,
            parent_id TEXT NOT NULL DEFAULT '', title TEXT NOT NULL,
            sort INTEGER NOT NULL DEFAULT 0, collapsed INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS binder_items(
            entity_kind TEXT NOT NULL, entity_id TEXT NOT NULL,
            group_key TEXT NOT NULL, folder_id TEXT NOT NULL DEFAULT '',
            sort INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(entity_kind, entity_id, group_key));
         CREATE TABLE IF NOT EXISTS binder_state(
            key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS collections(
            id TEXT PRIMARY KEY, name TEXT NOT NULL,
            kind TEXT NOT NULL DEFAULT 'manual',
            conditions TEXT NOT NULL DEFAULT '[]',
            created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS collection_items(
            collection_id TEXT NOT NULL, entity_kind TEXT NOT NULL,
            entity_id TEXT NOT NULL, sort INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(collection_id, entity_kind, entity_id));
         CREATE TABLE IF NOT EXISTS custom_field_defs(
            id TEXT PRIMARY KEY, name TEXT NOT NULL,
            field_type TEXT NOT NULL DEFAULT 'text',
            options TEXT NOT NULL DEFAULT '[]',
            applies_to TEXT NOT NULL DEFAULT 'all',
            sort INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS custom_field_values(
            field_id TEXT NOT NULL, entity_kind TEXT NOT NULL,
            entity_id TEXT NOT NULL, value TEXT NOT NULL DEFAULT '',
            updated_at INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(field_id, entity_kind, entity_id));
         CREATE TABLE IF NOT EXISTS bulk_undo_log(
            id TEXT PRIMARY KEY, created_at INTEGER NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            payload TEXT NOT NULL, undone INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS entity_notes(
            entity_kind TEXT NOT NULL, entity_id TEXT NOT NULL,
            body TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(entity_kind, entity_id));
         CREATE TABLE IF NOT EXISTS bookmarks(
            id TEXT PRIMARY KEY, scene_id TEXT NOT NULL,
            lang TEXT NOT NULL DEFAULT 'zh',
            start INTEGER NOT NULL, end INTEGER NOT NULL,
            quote TEXT NOT NULL DEFAULT '', label TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS corkboard_pos(
            scene_id TEXT PRIMARY KEY, x REAL NOT NULL DEFAULT 0,
            y REAL NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS revision_rounds(
            id TEXT PRIMARY KEY, number INTEGER NOT NULL, name TEXT NOT NULL DEFAULT '',
            color TEXT NOT NULL DEFAULT '#e5534b', underline INTEGER NOT NULL DEFAULT 1,
            active INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL DEFAULT 0,
            closed_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS revision_ops(
            id TEXT PRIMARY KEY, round_id TEXT NOT NULL, scene_id TEXT NOT NULL,
            lang TEXT NOT NULL DEFAULT 'zh', kind TEXT NOT NULL,
            start INTEGER NOT NULL DEFAULT 0, end INTEGER NOT NULL DEFAULT 0,
            old_text TEXT NOT NULL DEFAULT '', new_text TEXT NOT NULL DEFAULT '',
            anchor_hash TEXT NOT NULL DEFAULT '', context_before TEXT NOT NULL DEFAULT '',
            context_after TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'pending',
            created_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS annotation_replies(
            id TEXT PRIMARY KEY, annotation_id TEXT NOT NULL, author TEXT NOT NULL DEFAULT '',
            body TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS footnotes(
            id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, lang TEXT NOT NULL DEFAULT 'zh',
            label TEXT NOT NULL, body TEXT NOT NULL DEFAULT '',
            kind TEXT NOT NULL DEFAULT 'footnote', sort INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS writing_goals(
            kind TEXT NOT NULL, scope_id TEXT NOT NULL DEFAULT '',
            target INTEGER NOT NULL DEFAULT 0, deadline INTEGER NOT NULL DEFAULT 0,
            paused INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(kind, scope_id));
         CREATE TABLE IF NOT EXISTS writing_events(
            id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, lang TEXT NOT NULL DEFAULT 'zh',
            delta_words INTEGER NOT NULL DEFAULT 0, total_words INTEGER NOT NULL DEFAULT 0,
            at INTEGER NOT NULL DEFAULT 0, source TEXT NOT NULL DEFAULT 'save');
         CREATE TABLE IF NOT EXISTS replace_ops(
            id TEXT PRIMARY KEY, created_at INTEGER NOT NULL DEFAULT 0,
            description TEXT NOT NULL DEFAULT '', payload TEXT NOT NULL DEFAULT '[]',
            undone INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS check_runs(
            id TEXT PRIMARY KEY, created_at INTEGER NOT NULL DEFAULT 0,
            total INTEGER NOT NULL DEFAULT 0, by_rule TEXT NOT NULL DEFAULT '{}',
            by_chapter TEXT NOT NULL DEFAULT '{}', duration_ms INTEGER NOT NULL DEFAULT 0,
            note TEXT NOT NULL DEFAULT '');
         CREATE TABLE IF NOT EXISTS ai_candidates(
            id TEXT PRIMARY KEY, group_id TEXT NOT NULL, scene_id TEXT NOT NULL DEFAULT '',
            lang TEXT NOT NULL DEFAULT 'zh', sel_start INTEGER NOT NULL DEFAULT -1,
            sel_end INTEGER NOT NULL DEFAULT -1, original TEXT NOT NULL DEFAULT '',
            original_hash TEXT NOT NULL DEFAULT '', candidate TEXT NOT NULL DEFAULT '',
            reason TEXT NOT NULL DEFAULT '', model TEXT NOT NULL DEFAULT '',
            prompt_id TEXT NOT NULL DEFAULT '', prompt_version TEXT NOT NULL DEFAULT '',
            temperature REAL NOT NULL DEFAULT 0, elapsed_ms INTEGER NOT NULL DEFAULT 0,
            tokens_est INTEGER NOT NULL DEFAULT 0, citations TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'pending', snapshot_body TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS prompt_experiments(
            id TEXT PRIMARY KEY, name TEXT NOT NULL, task TEXT NOT NULL DEFAULT '',
            body TEXT NOT NULL DEFAULT '', version INTEGER NOT NULL DEFAULT 1,
            variables TEXT NOT NULL DEFAULT '', parent_id TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS ai_eval_runs(
            id TEXT PRIMARY KEY, created_at INTEGER NOT NULL DEFAULT 0,
            model TEXT NOT NULL DEFAULT '', prompt_version TEXT NOT NULL DEFAULT '',
            results TEXT NOT NULL DEFAULT '[]', note TEXT NOT NULL DEFAULT '');
         CREATE TABLE IF NOT EXISTS style_cards(
            id TEXT PRIMARY KEY, name TEXT NOT NULL, sample TEXT NOT NULL DEFAULT '',
            note TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS ai_segments(
            id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, lang TEXT NOT NULL DEFAULT 'zh',
            start INTEGER NOT NULL DEFAULT 0, end INTEGER NOT NULL DEFAULT 0,
            text_hash TEXT NOT NULL DEFAULT '', model TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS foreshadow_marks(
            id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, label TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'open', note TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS research_items(
            id TEXT PRIMARY KEY, kind TEXT NOT NULL DEFAULT 'note',
            title TEXT NOT NULL, body TEXT NOT NULL DEFAULT '',
            path TEXT NOT NULL DEFAULT '', url TEXT NOT NULL DEFAULT '',
            tags TEXT NOT NULL DEFAULT '', summary TEXT NOT NULL DEFAULT '',
            links TEXT NOT NULL DEFAULT '[]',
            compile_include INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS research_bookmarks(
            id TEXT PRIMARY KEY, research_id TEXT NOT NULL,
            page INTEGER NOT NULL DEFAULT 1, label TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS beats(
            id TEXT PRIMARY KEY, title TEXT NOT NULL,
            body TEXT NOT NULL DEFAULT '', group_name TEXT NOT NULL DEFAULT '',
            color TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '',
            x REAL NOT NULL DEFAULT 0, y REAL NOT NULL DEFAULT 0,
            image_ref TEXT NOT NULL DEFAULT '', act TEXT NOT NULL DEFAULT '',
            point TEXT NOT NULL DEFAULT '',
            target_words INTEGER NOT NULL DEFAULT 0,
            target_scenes INTEGER NOT NULL DEFAULT 0,
            sort INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS beat_links(
            id TEXT PRIMARY KEY, from_beat TEXT NOT NULL, to_beat TEXT NOT NULL,
            kind TEXT NOT NULL DEFAULT '先后', description TEXT NOT NULL DEFAULT '',
            updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS beat_scenes(
            beat_id TEXT NOT NULL, scene_id TEXT NOT NULL,
            PRIMARY KEY(beat_id, scene_id));
         CREATE TABLE IF NOT EXISTS structure_ops(
            id TEXT PRIMARY KEY, created_at INTEGER NOT NULL DEFAULT 0,
            kind TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '',
            payload TEXT NOT NULL DEFAULT '{}', undone INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS entity_ext(
            entity_kind TEXT NOT NULL, entity_id TEXT NOT NULL,
            data TEXT NOT NULL DEFAULT '{}', updated_at INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(entity_kind, entity_id));
         CREATE TABLE IF NOT EXISTS map_hotspots(
            id TEXT PRIMARY KEY, world_id TEXT NOT NULL,
            label TEXT NOT NULL DEFAULT '', x REAL NOT NULL DEFAULT 0,
            y REAL NOT NULL DEFAULT 0, linked_world_id TEXT NOT NULL DEFAULT '',
            note TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS milestones(
            id TEXT PRIMARY KEY, scope TEXT NOT NULL DEFAULT 'book',
            scope_id TEXT NOT NULL DEFAULT '', name TEXT NOT NULL,
            note TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS milestone_items(
            milestone_id TEXT NOT NULL, scene_id TEXT NOT NULL,
            lang TEXT NOT NULL DEFAULT 'zh', version_id TEXT NOT NULL,
            words INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(milestone_id, scene_id, lang));
         CREATE TABLE IF NOT EXISTS timelines(
            id TEXT PRIMARY KEY, title TEXT NOT NULL,
            kind TEXT NOT NULL DEFAULT 'worldline',
            description TEXT NOT NULL DEFAULT '',
            sort INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS timeline_groups(
            id TEXT PRIMARY KEY, timeline_id TEXT NOT NULL,
            title TEXT NOT NULL, collapsed INTEGER NOT NULL DEFAULT 0,
            sort INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS timeline_event_links(
            event_id TEXT NOT NULL, scene_id TEXT NOT NULL,
            PRIMARY KEY(event_id, scene_id));
         CREATE TABLE IF NOT EXISTS screenplay_elements(
            id TEXT PRIMARY KEY, scene_id TEXT NOT NULL,
            sort INTEGER NOT NULL DEFAULT 0,
            kind TEXT NOT NULL DEFAULT 'action',
            text TEXT NOT NULL DEFAULT '',
            dual_group TEXT NOT NULL DEFAULT '',
            revision_color TEXT NOT NULL DEFAULT '',
            updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS screenplay_scenes(
            scene_id TEXT PRIMARY KEY,
            scene_number TEXT NOT NULL DEFAULT '',
            locked INTEGER NOT NULL DEFAULT 0,
            revision_color TEXT NOT NULL DEFAULT '',
            updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS project_languages(
            code TEXT PRIMARY KEY, role TEXT NOT NULL DEFAULT 'target',
            label TEXT NOT NULL DEFAULT '',
            sort INTEGER NOT NULL DEFAULT 0,
            ratio_min REAL NOT NULL DEFAULT 0,
            ratio_max REAL NOT NULL DEFAULT 0,
            punctuation TEXT NOT NULL DEFAULT '',
            updated_at INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS translation_state(
            scene_id TEXT NOT NULL, lang TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'untranslated',
            source_hash TEXT NOT NULL DEFAULT '',
            target_hash TEXT NOT NULL DEFAULT '',
            updated_at INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(scene_id, lang));
         CREATE TABLE IF NOT EXISTS term_translations(
            term_id TEXT NOT NULL, lang TEXT NOT NULL,
            translation TEXT NOT NULL DEFAULT '',
            aliases TEXT NOT NULL DEFAULT '',
            forbidden TEXT NOT NULL DEFAULT '',
            example TEXT NOT NULL DEFAULT '',
            updated_at INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(term_id, lang));
         CREATE TABLE IF NOT EXISTS update_log(
            id TEXT PRIMARY KEY, created_at INTEGER NOT NULL DEFAULT 0,
            from_version TEXT NOT NULL DEFAULT '',
            to_version TEXT NOT NULL DEFAULT '',
            backup_path TEXT NOT NULL DEFAULT '',
            note TEXT NOT NULL DEFAULT '');",
    )
    .context("创建结构骨架表失败")?;
    for (table, col, decl) in REQUIRED_COLUMNS {
        if !column_names(conn, table).iter().any(|c| c == col) {
            conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {col} {decl}"))
                .with_context(|| format!("为 {table} 添加列 {col} 失败"))?;
        }
    }
    // v1.0 seeds (idempotent; only when the table is empty so a
    // user-deleted default is not resurrected on every open, except
    // the language pair which defines the legacy bilingual layout).
    conn.execute_batch(
        "INSERT INTO timelines(id,title,kind,description,sort,created_at,updated_at)
           SELECT 'tl-main','主时间线','worldline','',0,0,0
           WHERE NOT EXISTS (SELECT 1 FROM timelines);
         UPDATE timeline_events SET timeline_id='tl-main' WHERE timeline_id='';
         INSERT INTO project_languages(code,role,label,sort,ratio_min,ratio_max,punctuation,updated_at)
           SELECT 'zh','source','中文',0,0,0,'fullwidth',0
           WHERE NOT EXISTS (SELECT 1 FROM project_languages);
         INSERT INTO project_languages(code,role,label,sort,ratio_min,ratio_max,punctuation,updated_at)
           SELECT 'en','target','English',1,0.4,3.0,'halfwidth',0
           WHERE NOT EXISTS (SELECT 1 FROM project_languages WHERE code='en')
             AND EXISTS (SELECT 1 FROM project_languages WHERE code='zh' AND role='source');",
    ).context("初始化 v1.0 时间线/语言种子失败")?;
    conn.execute(
        "INSERT INTO project_config(key,value) VALUES('schema_version',?1) \
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        rusqlite::params![SCHEMA_VERSION.to_string()],
    ).context("写入 schema 版本号失败")?;
    conn.execute(
        "INSERT INTO project_config(key,value) VALUES('min_compatible_schema',?1) \
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        rusqlite::params![MIN_COMPATIBLE_SCHEMA.to_string()],
    ).context("写入最小兼容 schema 版本失败")?;
    Ok(())
}

impl Project {
    // ---- project config (status list / outliner config) ----

    pub fn project_config_get(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT value FROM project_config WHERE key=?1", params![key], |r| {
                r.get::<_, String>(0)
            })
            .ok()
    }

    pub fn project_config_set(&mut self, key: &str, value: &str) -> Result<()> {
        self.ensure_writable("保存项目配置")?;
        self.conn.execute(
            "INSERT INTO project_config(key,value) VALUES(?1,?2) \
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Project status list (R-03, customisable). Defaults when unset
    /// (old projects / read-only opens never error).
    pub fn status_list(&self) -> Vec<String> {
        self.project_config_get("status_list")
            .and_then(|j| serde_json::from_str::<Vec<String>>(&j).ok())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_STATUSES.iter().map(|s| s.to_string()).collect())
    }

    pub fn add_status(&mut self, status: &str) -> Result<Vec<String>> {
        self.ensure_writable("添加状态")?;
        let status = status.trim();
        anyhow::ensure!(!status.is_empty(), "状态名不能为空");
        let mut list = self.status_list();
        if !list.iter().any(|s| s == status) {
            list.push(status.to_string());
            self.project_config_set("status_list", &serde_json::to_string(&list)?)?;
        }
        Ok(list)
    }

    pub fn remove_status(&mut self, status: &str) -> Result<Vec<String>> {
        self.ensure_writable("删除状态")?;
        let mut list = self.status_list();
        anyhow::ensure!(list.len() > 1, "至少保留一个状态");
        list.retain(|s| s != status);
        self.project_config_set("status_list", &serde_json::to_string(&list)?)?;
        Ok(list)
    }

    // ---- entity metadata (R-03) ----

    /// Metadata for one entity; missing tables/columns (read-only
    /// old project) degrade to defaults instead of erroring.
    pub fn entity_meta(&self, kind: &str, id: &str) -> EntityMeta {
        let mut meta = EntityMeta { kind: kind.into(), id: id.into(), ..Default::default() };
        match kind {
            "scene" => {
                if let Ok((status, pov, location, conflict)) = self.conn.query_row(
                    "SELECT status,pov,location,conflict FROM scenes WHERE id=?1",
                    params![id],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?, r.get::<_, String>(3)?))) {
                    meta.status = status;
                    meta.pov = pov;
                    meta.location = location;
                    meta.conflict = conflict;
                }
                if let Ok(row) = self.conn.query_row(
                    "SELECT synopsis,label,label_color,target_words,completion,notes,\
                     compile_include,timeline_event_id,characters_present \
                     FROM scenes WHERE id=?1",
                    params![id],
                    |r| Ok((
                        r.get::<_, String>(0)?, r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?, r.get::<_, i64>(3)?,
                        r.get::<_, i64>(4)?, r.get::<_, String>(5)?,
                        r.get::<_, i64>(6)?, r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                    )),
                ) {
                    meta.synopsis = row.0;
                    meta.label = row.1;
                    meta.label_color = row.2;
                    meta.target_words = row.3;
                    meta.completion_manual = row.4;
                    meta.notes = row.5;
                    meta.compile_include = row.6 != 0;
                    meta.timeline_event_id = row.7;
                    meta.characters_present = row.8;
                }
            }
            "chapter" => {
                if let Ok(status) = self.conn.query_row(
                    "SELECT status FROM chapters WHERE id=?1", params![id],
                    |r| r.get::<_, String>(0)) {
                    meta.status = status;
                }
                self.fill_label_meta("chapters", id, &mut meta);
            }
            "character" => {
                if let Ok(status) = self.conn.query_row(
                    "SELECT status FROM characters WHERE id=?1", params![id],
                    |r| r.get::<_, String>(0)) {
                    meta.status = status;
                }
                self.fill_label_meta("characters", id, &mut meta);
            }
            "world" => {
                if let Ok((status, tags)) = self.conn.query_row(
                    "SELECT status,tags FROM world_entries WHERE id=?1", params![id],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                    meta.status = status;
                    meta.label = tags;
                }
                self.fill_label_meta("world_entries", id, &mut meta);
            }
            "event" => {
                self.fill_label_meta("timeline_events", id, &mut meta);
                if let Ok(s) = self.conn.query_row(
                    "SELECT status FROM timeline_events WHERE id=?1", params![id],
                    |r| r.get::<_, String>(0)) {
                    meta.status = s;
                }
            }
            "term" => {
                if let Ok(category) = self.conn.query_row(
                    "SELECT category FROM terms WHERE id=?1", params![id],
                    |r| r.get::<_, String>(0)) {
                    meta.label = category;
                }
                self.fill_label_meta("terms", id, &mut meta);
                if let Ok(s) = self.conn.query_row(
                    "SELECT status FROM terms WHERE id=?1", params![id],
                    |r| r.get::<_, String>(0)) {
                    meta.status = s;
                }
            }
            _ => {}
        }
        meta
    }

    fn fill_label_meta(&self, table: &str, id: &str, meta: &mut EntityMeta) {
        if let Ok((synopsis, label, color)) = self.conn.query_row(
            &format!("SELECT synopsis,label,label_color FROM {table} WHERE id=?1"),
            params![id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
        ) {
            meta.synopsis = synopsis;
            if !label.is_empty() { meta.label = label; }
            meta.label_color = color;
        } else if let Ok((label, color)) = self.conn.query_row(
            &format!("SELECT label,label_color FROM {table} WHERE id=?1"),
            params![id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        ) {
            if !label.is_empty() { meta.label = label; }
            meta.label_color = color;
        }
    }

    pub fn save_entity_meta(&mut self, meta: &EntityMeta) -> Result<()> {
        self.ensure_writable("保存元数据")?;
        anyhow::ensure!(meta.target_words >= 0, "目标字数不能为负");
        anyhow::ensure!((-1..=100).contains(&meta.completion_manual),
            "完成度须在 0–100（或留空自动计算）");
        if meta.label_color.starts_with('#') {
            anyhow::ensure!(
                meta.label_color.len() == 7
                    && meta.label_color[1..].chars().all(|c| c.is_ascii_hexdigit()),
                "标签颜色须为 #RRGGBB 格式");
        }
        let now = now_secs();
        match meta.kind.as_str() {
            "scene" => {
                self.conn.execute(
                    "UPDATE scenes SET status=?1,pov=?2,location=?3,conflict=?4,\
                     synopsis=?5,label=?6,label_color=?7,target_words=?8,completion=?9,\
                     notes=?10,compile_include=?11,timeline_event_id=?12,\
                     characters_present=?13,updated_at=?14 WHERE id=?15",
                    params![meta.status, meta.pov, meta.location, meta.conflict,
                        meta.synopsis, meta.label, meta.label_color, meta.target_words,
                        meta.completion_manual, meta.notes,
                        i64::from(meta.compile_include), meta.timeline_event_id,
                        meta.characters_present, now, meta.id],
                )?;
            }
            "chapter" => {
                self.conn.execute(
                    "UPDATE chapters SET status=?1,synopsis=?2,label=?3,label_color=?4,\
                     updated_at=?5 WHERE id=?6",
                    params![meta.status, meta.synopsis, meta.label, meta.label_color, now, meta.id])?;
            }
            "character" => {
                self.conn.execute(
                    "UPDATE characters SET status=?1,synopsis=?2,label=?3,label_color=?4,\
                     updated_at=?5 WHERE id=?6",
                    params![meta.status, meta.synopsis, meta.label, meta.label_color, now, meta.id])?;
            }
            "world" => {
                self.conn.execute(
                    "UPDATE world_entries SET status=?1,synopsis=?2,label=?3,label_color=?4,\
                     updated_at=?5 WHERE id=?6",
                    params![meta.status, meta.synopsis, meta.label, meta.label_color, now, meta.id])?;
            }
            "event" => {
                self.conn.execute(
                    "UPDATE timeline_events SET status=?1,label=?2,label_color=?3,\
                     updated_at=?4 WHERE id=?5",
                    params![meta.status, meta.label, meta.label_color, now, meta.id])?;
            }
            "term" => {
                self.conn.execute(
                    "UPDATE terms SET status=?1,label=?2,label_color=?3,updated_at=?4 WHERE id=?5",
                    params![meta.status, meta.label, meta.label_color, now, meta.id])?;
            }
            other => anyhow::bail!("未知实体类型: {other}"),
        }
        self.touch();
        Ok(())
    }

    /// Scenes excluded from compilation (compile_include=0).
    pub fn compile_excluded_scene_ids(&self) -> std::collections::HashSet<String> {
        let mut out = std::collections::HashSet::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT id FROM scenes WHERE compile_include=0") {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    // ---- Binder folders / assignments (R-01) ----

    pub fn binder_folders(&self) -> Vec<BinderFolder> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,group_key,parent_id,title,sort,collapsed FROM binder_folders \
             ORDER BY group_key, sort, title") else { return Vec::new() };
        match stmt.query_map([], |r| Ok(BinderFolder {
            id: r.get(0)?, group: r.get(1)?, parent_id: r.get(2)?,
            title: r.get(3)?, sort: r.get(4)?, collapsed: r.get::<_, i64>(5)? != 0,
        })) {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn create_binder_folder(&mut self, group: &str, parent_id: &str, title: &str)
        -> Result<BinderFolder> {
        self.ensure_writable("新建 Binder 文件夹")?;
        anyhow::ensure!(BINDER_GROUPS.iter().any(|(k, _)| *k == group),
            "未知 Binder 分组: {group}");
        if !parent_id.is_empty() {
            let parent = self.binder_folders().into_iter().find(|f| f.id == parent_id)
                .ok_or_else(|| anyhow::anyhow!("父文件夹不存在"))?;
            anyhow::ensure!(parent.group == group, "父文件夹属于其他分组");
        }
        let sort: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort),0)+10 FROM binder_folders \
             WHERE group_key=?1 AND parent_id=?2",
            params![group, parent_id], |r| r.get(0)).unwrap_or(10);
        let folder = BinderFolder {
            id: new_id("folder"), group: group.into(), parent_id: parent_id.into(),
            title: if title.trim().is_empty() { "新文件夹".into() } else { title.trim().into() },
            sort, collapsed: false,
        };
        self.conn.execute(
            "INSERT INTO binder_folders(id,group_key,parent_id,title,sort,collapsed,updated_at) \
             VALUES(?1,?2,?3,?4,?5,0,?6)",
            params![folder.id, folder.group, folder.parent_id, folder.title, folder.sort, now_secs()],
        )?;
        self.touch();
        Ok(folder)
    }

    pub fn rename_binder_folder(&mut self, id: &str, title: &str) -> Result<()> {
        self.ensure_writable("重命名 Binder 文件夹")?;
        anyhow::ensure!(!title.trim().is_empty(), "文件夹名不能为空");
        let n = self.conn.execute(
            "UPDATE binder_folders SET title=?1,updated_at=?2 WHERE id=?3",
            params![title.trim(), now_secs(), id])?;
        anyhow::ensure!(n > 0, "文件夹不存在");
        self.touch();
        Ok(())
    }

    /// Delete a folder (and descendant folders). Entities are NOT
    /// deleted: their assignment returns to the group root.
    pub fn delete_binder_folder(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除 Binder 文件夹")?;
        let folders = self.binder_folders();
        anyhow::ensure!(folders.iter().any(|f| f.id == id), "文件夹不存在");
        let mut doomed = vec![id.to_string()];
        loop {
            let mut grew = false;
            for f in &folders {
                if doomed.contains(&f.parent_id) && !doomed.contains(&f.id) {
                    doomed.push(f.id.clone());
                    grew = true;
                }
            }
            if !grew { break; }
        }
        for fid in &doomed {
            self.conn.execute(
                "UPDATE binder_items SET folder_id='' WHERE folder_id=?1", params![fid])?;
            self.conn.execute("DELETE FROM binder_folders WHERE id=?1", params![fid])?;
        }
        self.touch();
        Ok(())
    }

    /// Collapsed state for groups/chapters (key e.g. `group:manuscript`,
    /// `chapter:<id>`); folder collapse lives on the folder row.
    pub fn binder_collapsed(&self, key: &str) -> bool {
        self.conn.query_row(
            "SELECT value FROM binder_state WHERE key=?1", params![key],
            |r| r.get::<_, String>(0)).map(|v| v == "1").unwrap_or(false)
    }

    pub fn set_binder_collapsed(&mut self, key: &str, collapsed: bool) -> Result<()> {
        self.ensure_writable("折叠/展开 Binder")?;
        if let Some(fid) = key.strip_prefix("folder:") {
            self.conn.execute(
                "UPDATE binder_folders SET collapsed=?1 WHERE id=?2",
                params![i64::from(collapsed), fid])?;
        } else {
            self.conn.execute(
                "INSERT INTO binder_state(key,value) VALUES(?1,?2) \
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![key, if collapsed { "1" } else { "0" }])?;
        }
        Ok(())
    }

    fn binder_assignments(&self) -> HashMap<(String, String, String), (String, i64)> {
        let mut out = HashMap::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT entity_kind,entity_id,group_key,folder_id,sort FROM binder_items") {
            if let Ok(rows) = stmt.query_map([], |r| Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                r.get::<_, String>(3)?, r.get::<_, i64>(4)?))) {
                for (k, id, g, f, s) in rows.flatten() {
                    out.insert((k, id, g), (f, s));
                }
            }
        }
        out
    }

    /// All Binder entries across the seven groups (unsorted within
    /// group except natural entity order; the UI tree-sorts by
    /// folder + sort, chapters/scenes keep manuscript order).
    pub fn binder_entries(&self) -> Vec<BinderEntry> {
        let assign = self.binder_assignments();
        let mut out: Vec<BinderEntry> = Vec::new();
        let push = |mut e: BinderEntry, out: &mut Vec<BinderEntry>| {
            if let Some((folder, sort)) =
                assign.get(&(e.kind.clone(), e.id.clone(), e.group.clone())) {
                e.folder_id = folder.clone();
                e.sort = *sort;
            }
            out.push(e);
        };
        // Manuscript: chapters + scenes
        for ch in self.chapters() {
            let scenes = self.scenes(&ch.id);
            let words: usize = scenes.iter()
                .map(|sc| count_words(&self.read_scene_body(&sc.id, "zh"))).sum();
            let meta = self.entity_meta("chapter", &ch.id);
            push(BinderEntry {
                kind: "chapter".into(), id: ch.id.clone(), group: "manuscript".into(),
                title: ch.title.clone(), subtitle: format!("{} 场景", scenes.len()),
                status: ch.status.clone(), label: meta.label, label_color: meta.label_color,
                words: Some(words), child_count: Some(scenes.len()),
                sort: ch.sort, icon: "❏".into(), ..Default::default()
            }, &mut out);
            for sc in scenes {
                let meta = self.entity_meta("scene", &sc.id);
                push(BinderEntry {
                    kind: "scene".into(), id: sc.id.clone(), group: "manuscript".into(),
                    title: sc.title.clone(),
                    subtitle: if sc.pov.is_empty() { ch.title.clone() }
                        else { format!("{} · POV {}", ch.title, sc.pov) },
                    status: sc.status.clone(), label: meta.label,
                    label_color: meta.label_color,
                    words: Some(count_words(&self.read_scene_body(&sc.id, "zh"))),
                    chapter_id: ch.id.clone(), sort: sc.sort, icon: "¶".into(),
                    ..Default::default()
                }, &mut out);
            }
        }
        // Research: files under Research/ + Knowledge docs + terms
        for (rel, size) in self.research_files() {
            let title = rel.rsplit('/').next().unwrap_or(&rel).to_string();
            let words = if rel.ends_with(".md") || rel.ends_with(".txt") {
                std::fs::read_to_string(self.dir.join("Research").join(&rel)).ok()
                    .map(|t| count_words(&t))
            } else { None };
            push(BinderEntry {
                kind: "research".into(), id: rel.clone(), group: "research".into(),
                title, subtitle: format!("{rel} · {size} 字节"),
                words, icon: "▤".into(), ..Default::default()
            }, &mut out);
        }
        let inventory = self.knowledge_inventory();
        let doc_count: usize = inventory.iter().map(|(_, n, _)| n).sum();
        push(BinderEntry {
            kind: "knowledge".into(), id: "knowledge".into(), group: "research".into(),
            title: "Knowledge 知识库".into(),
            subtitle: "文档清单与检索（点击打开）".into(),
            child_count: Some(doc_count), icon: "▥".into(), ..Default::default()
        }, &mut out);
        for term in self.terms() {
            let meta = self.entity_meta("term", &term.id);
            push(BinderEntry {
                kind: "term".into(), id: term.id.clone(), group: "research".into(),
                title: format!("{} → {}", term.zh, term.en),
                subtitle: term.category.clone(), status: meta.status,
                label: meta.label, label_color: meta.label_color,
                icon: "§".into(), ..Default::default()
            }, &mut out);
        }
        // Characters / Worldbuilding
        for c in self.characters() {
            let meta = self.entity_meta("character", &c.id);
            push(BinderEntry {
                kind: "character".into(), id: c.id.clone(), group: "characters".into(),
                title: c.name.clone(), subtitle: c.identity.clone(),
                status: c.status.clone(), label: meta.label, label_color: meta.label_color,
                words: Some(count_words(&c.background)), icon: "◉".into(),
                ..Default::default()
            }, &mut out);
        }
        for e in self.world_entries() {
            let meta = self.entity_meta("world", &e.id);
            push(BinderEntry {
                kind: "world".into(), id: e.id.clone(), group: "worldbuilding".into(),
                title: e.title.clone(), subtitle: e.category.clone(),
                status: e.status.clone(), label: meta.label, label_color: meta.label_color,
                words: Some(count_words(&e.body)), icon: "◐".into(),
                ..Default::default()
            }, &mut out);
        }
        // Plot: scene cards + dependency overview
        let scenes = self.all_scenes();
        let title_of = |id: &str| scenes.iter().find(|s| s.id == id)
            .map(|s| s.title.clone()).unwrap_or_else(|| "（已删除）".into());
        for sc in &scenes {
            let meta = self.entity_meta("scene", &sc.id);
            push(BinderEntry {
                kind: "plot_scene".into(), id: sc.id.clone(), group: "plot".into(),
                title: sc.title.clone(),
                subtitle: if sc.conflict.is_empty() { "场景卡（点击打开 Plot）".into() }
                    else { sc.conflict.clone() },
                status: sc.status.clone(), label: meta.label,
                label_color: meta.label_color,
                words: Some(count_words(&self.read_scene_body(&sc.id, "zh"))),
                chapter_id: sc.chapter_id.clone(), sort: sc.sort, icon: "⧉".into(),
                ..Default::default()
            }, &mut out);
        }
        for dep in self.scene_deps() {
            push(BinderEntry {
                kind: "plot_dep".into(), id: dep.id.clone(), group: "plot".into(),
                title: format!("{} → {}", title_of(&dep.from_scene), title_of(&dep.to_scene)),
                subtitle: format!("依赖 · {}", dep.kind),
                icon: "→".into(), ..Default::default()
            }, &mut out);
        }
        // Timeline / Trash
        for ev in self.timeline_events() {
            let meta = self.entity_meta("event", &ev.id);
            push(BinderEntry {
                kind: "event".into(), id: ev.id.clone(), group: "timeline".into(),
                title: ev.title.clone(),
                subtitle: if ev.story_time.is_empty() { ev.location.clone() }
                    else { ev.story_time.clone() },
                status: meta.status, label: meta.label, label_color: meta.label_color,
                icon: "◷".into(), ..Default::default()
            }, &mut out);
        }
        for item in self.trash_items() {
            push(BinderEntry {
                kind: "trash".into(), id: item.id.clone(), group: "trash".into(),
                title: item.title.clone(),
                subtitle: format!("{} · 删除于 {}", item.kind, format_time(item.deleted_at)),
                status: item.kind.clone(), icon: "♲".into(), ..Default::default()
            }, &mut out);
        }
        out
    }

    /// Files under Research/ as (relative path, byte size), sorted.
    pub fn research_files(&self) -> Vec<(String, u64)> {
        fn walk(dir: &std::path::Path, base: &std::path::Path, out: &mut Vec<(String, u64)>) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    let path = e.path();
                    if path.is_dir() {
                        walk(&path, base, out);
                    } else if let Ok(rel) = path.strip_prefix(base) {
                        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                        out.push((rel.to_string_lossy().replace('\\', "/"), size));
                    }
                }
            }
        }
        let base = self.dir.join("Research");
        let mut out = Vec::new();
        walk(&base, &base, &mut out);
        out.sort();
        out
    }

    /// Assign an entry to a folder ("" = group root). Organisation
    /// only: manuscript order / scene chapter are untouched.
    pub fn assign_binder_folder(&mut self, kind: &str, id: &str, group: &str, folder_id: &str)
        -> Result<()> {
        self.ensure_writable("移动 Binder 条目到文件夹")?;
        if !folder_id.is_empty() {
            let folder = self.binder_folders().into_iter().find(|f| f.id == folder_id)
                .ok_or_else(|| anyhow::anyhow!("文件夹不存在"))?;
            anyhow::ensure!(folder.group == group,
                "文件夹属于 {} 分组，不能放入 {} 条目",
                binder_group_label(&folder.group), binder_group_label(group));
        }
        let sort: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort),0)+10 FROM binder_items \
             WHERE group_key=?1 AND folder_id=?2",
            params![group, folder_id], |r| r.get(0)).unwrap_or(10);
        self.conn.execute(
            "INSERT INTO binder_items(entity_kind,entity_id,group_key,folder_id,sort) \
             VALUES(?1,?2,?3,?4,?5) ON CONFLICT(entity_kind,entity_id,group_key) \
             DO UPDATE SET folder_id=excluded.folder_id, sort=excluded.sort",
            params![kind, id, group, folder_id, sort])?;
        self.touch();
        Ok(())
    }

    fn write_binder_sorts(&mut self, group: &str, folder_id: &str,
                          ordered: &[(String, String)]) -> Result<()> {
        for (i, (kind, id)) in ordered.iter().enumerate() {
            self.conn.execute(
                "INSERT INTO binder_items(entity_kind,entity_id,group_key,folder_id,sort) \
                 VALUES(?1,?2,?3,?4,?5) ON CONFLICT(entity_kind,entity_id,group_key) \
                 DO UPDATE SET folder_id=excluded.folder_id, sort=excluded.sort",
                params![kind, id, group, folder_id, (i as i64 + 1) * 10])?;
        }
        Ok(())
    }

    /// Sibling entries (same group + folder), in Binder order.
    fn binder_siblings(&self, group: &str, folder_id: &str) -> Vec<BinderEntry> {
        let mut siblings: Vec<BinderEntry> = self.binder_entries().into_iter()
            .filter(|e| e.group == group && e.folder_id == folder_id
                && e.kind != "chapter" && e.kind != "scene")
            .collect();
        siblings.sort_by_key(|e| e.sort);
        siblings
    }

    /// ↑/↓ reorder one Binder entry. Chapters/scenes reorder the
    /// manuscript itself; other entities reorder within their folder.
    pub fn reorder_binder_entry(&mut self, kind: &str, id: &str, group: &str, delta: i64)
        -> Result<()> {
        self.ensure_writable("Binder 排序")?;
        match kind {
            "chapter" => self.move_chapter(id, delta),
            "scene" | "plot_scene" => {
                let chapter_id = self.all_scenes().into_iter().find(|s| s.id == id)
                    .map(|s| s.chapter_id)
                    .ok_or_else(|| anyhow::anyhow!("场景不存在"))?;
                self.move_scene(&chapter_id, id, delta)
            }
            "trash" => anyhow::bail!("回收站按删除时间排序，不可手动排序"),
            _ => {
                let entry = self.binder_entries().into_iter()
                    .find(|e| e.kind == kind && e.id == id && e.group == group)
                    .ok_or_else(|| anyhow::anyhow!("Binder 条目不存在"))?;
                let siblings = self.binder_siblings(group, &entry.folder_id);
                let Some(pos) = siblings.iter().position(|e| e.kind == kind && e.id == id)
                else { return Ok(()) };
                let new_pos = pos as i64 + delta;
                if new_pos < 0 || new_pos as usize >= siblings.len() {
                    return Ok(());
                }
                let mut ordered: Vec<(String, String)> =
                    siblings.iter().map(|e| (e.kind.clone(), e.id.clone())).collect();
                ordered.swap(pos, new_pos as usize);
                self.write_binder_sorts(group, &entry.folder_id, &ordered)?;
                self.touch();
                Ok(())
            }
        }
    }

    /// Drag chapter to a manuscript index (Binder drag; export and
    /// Plot order follow because they read the same `chapters.sort`).
    pub fn move_chapter_to(&mut self, id: &str, target_index: usize) -> Result<()> {
        self.ensure_writable("移动章节")?;
        let ids: Vec<String> = self.chapters().iter().map(|c| c.id.clone()).collect();
        anyhow::ensure!(ids.iter().any(|c| c == id), "章节不存在");
        for (i, cid) in reorder_ids(&ids, id, target_index).iter().enumerate() {
            self.conn.execute("UPDATE chapters SET sort=?1 WHERE id=?2",
                params![i as i64 + 1, cid])?;
        }
        self.touch();
        Ok(())
    }

    /// Drag-and-drop: entry dropped onto another entry.
    /// Scene→scene/chapter moves in the manuscript (cross-chapter
    /// included, references keep their scene id); chapter→chapter
    /// reorders chapters; other entities adopt the target's folder
    /// and insert before it.
    pub fn binder_drop_on_entry(&mut self,
        drag: (&str, &str, &str), target: (&str, &str, &str)) -> Result<()> {
        self.ensure_writable("Binder 拖拽排序")?;
        let (dk, did, dgroup) = drag;
        let (tk, tid, tgroup) = target;
        if dk == tk && did == tid {
            return Ok(());
        }
        match dk {
            "scene" | "plot_scene" => {
                match tk {
                    "scene" | "plot_scene" => {
                        let target_scene = self.all_scenes().into_iter()
                            .find(|s| s.id == tid)
                            .ok_or_else(|| anyhow::anyhow!("目标场景不存在"))?;
                        let index = self.scenes(&target_scene.chapter_id).iter()
                            .position(|s| s.id == tid).unwrap_or(0);
                        self.move_scene_to(did, &target_scene.chapter_id, index)
                    }
                    "chapter" => {
                        let count = self.scenes(tid).len();
                        self.move_scene_to(did, tid, count)
                    }
                    _ => anyhow::bail!("场景只能拖到场景或章节上改顺序（拖到文件夹只是归类）"),
                }
            }
            "chapter" => {
                anyhow::ensure!(tk == "chapter", "章节只能拖到章节上改顺序");
                let index = self.chapters().iter().position(|c| c.id == tid)
                    .ok_or_else(|| anyhow::anyhow!("目标章节不存在"))?;
                self.move_chapter_to(did, index)
            }
            _ => {
                anyhow::ensure!(dgroup == tgroup, "不能跨分组拖拽条目");
                let target_entry = self.binder_entries().into_iter()
                    .find(|e| e.kind == tk && e.id == tid && e.group == tgroup)
                    .ok_or_else(|| anyhow::anyhow!("目标条目不存在"))?;
                let folder_id = target_entry.folder_id.clone();
                let siblings = self.binder_siblings(tgroup, &folder_id);
                let mut ordered: Vec<(String, String)> = siblings.iter()
                    .filter(|e| !(e.kind == dk && e.id == did))
                    .map(|e| (e.kind.clone(), e.id.clone())).collect();
                let pos = ordered.iter().position(|(k, i)| k == tk && i == tid)
                    .unwrap_or(ordered.len());
                ordered.insert(pos, (dk.to_string(), did.to_string()));
                self.write_binder_sorts(tgroup, &folder_id, &ordered)?;
                self.touch();
                Ok(())
            }
        }
    }

    /// Remove structure references for a deleted entity (best effort;
    /// resolved views also skip missing entities).
    pub(crate) fn cleanup_structure_refs(&mut self, kind: &str, id: &str) {
        let _ = self.conn.execute(
            "DELETE FROM binder_items WHERE entity_kind=?1 AND entity_id=?2",
            params![kind, id]);
        let _ = self.conn.execute(
            "DELETE FROM collection_items WHERE entity_kind=?1 AND entity_id=?2",
            params![kind, id]);
        let _ = self.conn.execute(
            "DELETE FROM custom_field_values WHERE entity_kind=?1 AND entity_id=?2",
            params![kind, id]);
        if kind == "scene" {
            let _ = self.conn.execute(
                "DELETE FROM binder_items WHERE entity_kind='plot_scene' AND entity_id=?1",
                params![id]);
            let _ = self.conn.execute(
                "DELETE FROM collection_items WHERE entity_kind='scene' AND entity_id=?1",
                params![id]);
        }
    }

    /// Batch-move entries to a folder. Returns (moved, errors).
    pub fn bulk_move_to_folder(&mut self, entries: &[(String, String, String)],
                               folder_id: &str) -> Result<(usize, Vec<String>)> {
        self.ensure_writable("批量移动到文件夹")?;
        let mut moved = 0;
        let mut errors = Vec::new();
        for (kind, id, group) in entries {
            match self.assign_binder_folder(kind, id, group, folder_id) {
                Ok(()) => moved += 1,
                Err(e) => errors.push(format!("{kind}/{id}: {e}")),
            }
        }
        Ok((moved, errors))
    }

    /// Batch-delete entries into the recycle bin (research files:
    /// text files only, content preserved in the trash payload).
    /// Returns (deleted, errors).
    pub fn bulk_delete_entries(&mut self, entries: &[(String, String, String)])
        -> Result<(usize, Vec<String>)> {
        self.ensure_writable("批量删除")?;
        let mut deleted = 0;
        let mut errors = Vec::new();
        for (kind, id, _group) in entries {
            let result = match kind.as_str() {
                "scene" | "plot_scene" => self.delete_scene(id),
                "chapter" => self.delete_chapter(id),
                "character" => self.delete_character(id),
                "world" => self.delete_world_entry(id),
                "event" => self.delete_timeline_event(id),
                "term" => self.delete_term(id),
                "trash" => self.trash_purge(id),
                "research" => self.delete_research_file(id),
                other => Err(anyhow::anyhow!("{other} 条目不支持批量删除")),
            };
            match result {
                Ok(()) => {
                    deleted += 1;
                    self.cleanup_structure_refs(kind, id);
                }
                Err(e) => errors.push(format!("{kind}/{id}: {e}")),
            }
        }
        Ok((deleted, errors))
    }

    fn delete_research_file(&mut self, rel: &str) -> Result<()> {
        self.ensure_writable("删除研究资料")?;
        anyhow::ensure!(!rel.contains(".."), "非法研究资料路径: {rel}");
        let path = self.dir.join("Research").join(rel);
        let content = std::fs::read_to_string(&path)
            .with_context(|| format!("研究资料不是可回收的文本文件: {rel}"))?;
        let title = rel.rsplit('/').next().unwrap_or(rel).to_string();
        self.trash_insert("research", rel, &title,
            serde_json::json!({"rel": rel, "content": content}))?;
        std::fs::remove_file(&path)?;
        self.touch();
        Ok(())
    }

    // ---- bulk metadata edit + one-step undo (R-03) ----

    /// Apply a metadata change to many entities as ONE undoable
    /// operation (prior values recorded in `bulk_undo_log`).
    pub fn bulk_update_meta(&mut self, entries: &[(String, String)],
                            change: &BulkChange) -> Result<usize> {
        self.ensure_writable("批量修改元数据")?;
        anyhow::ensure!(!change.is_empty(), "没有要批量修改的字段");
        let mut payload = Vec::new();
        let mut applied = 0;
        for (kind, id) in entries {
            if !matches!(kind.as_str(),
                "scene" | "chapter" | "character" | "world" | "event" | "term") {
                continue;
            }
            let prior = self.entity_meta(kind, id);
            payload.push(serde_json::json!({
                "kind": kind, "id": id,
                "status": prior.status, "label": prior.label,
                "label_color": prior.label_color, "pov": prior.pov,
                "compile_include": prior.compile_include,
            }));
            let mut meta = prior;
            if let Some(v) = &change.status { meta.status = v.clone(); }
            if let Some(v) = &change.label { meta.label = v.clone(); }
            if let Some(v) = &change.label_color { meta.label_color = v.clone(); }
            if kind == "scene" {
                if let Some(v) = &change.pov { meta.pov = v.clone(); }
                if let Some(v) = change.compile_include { meta.compile_include = v; }
            }
            self.save_entity_meta(&meta)?;
            applied += 1;
        }
        anyhow::ensure!(applied > 0, "没有可批量修改的条目（场景/章节/人物/设定/事件/术语）");
        self.conn.execute(
            "INSERT INTO bulk_undo_log(id,created_at,description,payload,undone) \
             VALUES(?1,?2,?3,?4,0)",
            params![new_id("bulk"), now_secs(),
                format!("批量修改 {applied} 项：{}", change.describe()),
                serde_json::Value::Array(payload).to_string()])?;
        self.log_activity(&format!("批量修改元数据 {applied} 项"));
        Ok(applied)
    }

    pub fn bulk_undo_description(&self) -> Option<String> {
        self.conn.query_row(
            "SELECT description FROM bulk_undo_log WHERE undone=0 \
             ORDER BY created_at DESC, rowid DESC LIMIT 1",
            [], |r| r.get::<_, String>(0)).ok()
    }

    /// Undo the most recent bulk metadata change in one step.
    pub fn undo_last_bulk(&mut self) -> Result<String> {
        self.ensure_writable("撤销批量修改")?;
        let (log_id, description, payload): (String, String, String) = self.conn.query_row(
            "SELECT id,description,payload FROM bulk_undo_log WHERE undone=0 \
             ORDER BY created_at DESC, rowid DESC LIMIT 1",
            [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(|_| anyhow::anyhow!("没有可撤销的批量修改"))?;
        // v0.8.1 R-06: Corkboard reorder logs an order snapshot
        // object instead of a metadata array; one undo restores the
        // whole chapter/scene order.
        if let Ok(obj) = serde_json::from_str::<serde_json::Value>(&payload) {
            if obj["kind"].as_str() == Some("order") {
                let restored = self.restore_order_snapshot(&obj)?;
                self.conn.execute(
                    "UPDATE bulk_undo_log SET undone=1 WHERE id=?1", params![log_id])?;
                return Ok(format!("已撤销：{description}（恢复 {restored} 项顺序）"));
            }
        }
        let items: Vec<serde_json::Value> = serde_json::from_str(&payload)?;
        let mut restored = 0;
        for item in &items {
            let kind = item["kind"].as_str().unwrap_or("");
            let id = item["id"].as_str().unwrap_or("");
            if kind.is_empty() || id.is_empty() { continue; }
            let mut meta = self.entity_meta(kind, id);
            meta.status = item["status"].as_str().unwrap_or("").into();
            meta.label = item["label"].as_str().unwrap_or("").into();
            meta.label_color = item["label_color"].as_str().unwrap_or("").into();
            if kind == "scene" {
                meta.pov = item["pov"].as_str().unwrap_or("").into();
                meta.compile_include = item["compile_include"].as_bool().unwrap_or(true);
            }
            if self.save_entity_meta(&meta).is_ok() {
                restored += 1;
            }
        }
        self.conn.execute(
            "UPDATE bulk_undo_log SET undone=1 WHERE id=?1", params![log_id])?;
        Ok(format!("已撤销：{description}（恢复 {restored} 项）"))
    }
}

impl Project {
    // ---- Collections (R-02) ----

    pub fn collections(&self) -> Vec<Collection> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,name,kind,conditions,created_at,updated_at FROM collections \
             ORDER BY created_at, name") else { return Vec::new() };
        match stmt.query_map([], |r| Ok(Collection {
            id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?,
            conditions: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
            created_at: r.get(4)?, updated_at: r.get(5)?,
        })) {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    fn validate_conditions(conditions: &[SmartCondition]) -> Result<()> {
        for c in conditions {
            anyhow::ensure!(SMART_FIELDS.iter().any(|(k, _)| *k == c.field)
                || c.field == "check_issues",
                "未知智能集合字段: {}", c.field);
            anyhow::ensure!(SMART_OPS.iter().any(|(k, _)| *k == c.op),
                "未知智能集合运算符: {}", c.op);
            if matches!(c.field.as_str(),
                "word_count" | "completion" | "updated_within_days" | "check_issues")
                && !matches!(c.op.as_str(), "between" | "is_true" | "is_false") {
                c.value.trim().parse::<f64>().map_err(|_| anyhow::anyhow!(
                    "字段 {} 需要数字值，收到「{}」", c.field, c.value))?;
            }
            if c.op == "between" {
                let parts: Vec<&str> = c.value.split('-').collect();
                anyhow::ensure!(parts.len() == 2
                    && parts.iter().all(|p| p.trim().parse::<f64>().is_ok()),
                    "区间须为 a-b 格式，收到「{}」", c.value);
            }
        }
        Ok(())
    }

    pub fn create_collection(&mut self, name: &str, kind: &str,
                             conditions: &[SmartCondition]) -> Result<Collection> {
        self.ensure_writable("新建集合")?;
        anyhow::ensure!(matches!(kind, "manual" | "smart"), "集合类型须为 manual/smart");
        if kind == "smart" {
            Self::validate_conditions(conditions)?;
        }
        let collection = Collection {
            id: new_id("col"),
            name: if name.trim().is_empty() { "新集合".into() } else { name.trim().into() },
            kind: kind.into(),
            conditions: conditions.to_vec(),
            created_at: now_secs(),
            updated_at: now_secs(),
        };
        self.conn.execute(
            "INSERT INTO collections(id,name,kind,conditions,created_at,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![collection.id, collection.name, collection.kind,
                serde_json::to_string(&collection.conditions)?,
                collection.created_at, collection.updated_at])?;
        self.touch();
        Ok(collection)
    }

    pub fn rename_collection(&mut self, id: &str, name: &str) -> Result<()> {
        self.ensure_writable("重命名集合")?;
        anyhow::ensure!(!name.trim().is_empty(), "集合名不能为空");
        let n = self.conn.execute(
            "UPDATE collections SET name=?1,updated_at=?2 WHERE id=?3",
            params![name.trim(), now_secs(), id])?;
        anyhow::ensure!(n > 0, "集合不存在");
        self.touch();
        Ok(())
    }

    pub fn update_smart_conditions(&mut self, id: &str,
                                   conditions: &[SmartCondition]) -> Result<()> {
        self.ensure_writable("修改智能集合条件")?;
        Self::validate_conditions(conditions)?;
        let n = self.conn.execute(
            "UPDATE collections SET conditions=?1,updated_at=?2 WHERE id=?3 AND kind='smart'",
            params![serde_json::to_string(conditions)?, now_secs(), id])?;
        anyhow::ensure!(n > 0, "智能集合不存在");
        self.touch();
        Ok(())
    }

    pub fn delete_collection(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除集合")?;
        self.conn.execute("DELETE FROM collection_items WHERE collection_id=?1", params![id])?;
        let n = self.conn.execute("DELETE FROM collections WHERE id=?1", params![id])?;
        anyhow::ensure!(n > 0, "集合不存在");
        self.touch();
        Ok(())
    }

    pub fn collection_add(&mut self, collection_id: &str, kind: &str, id: &str) -> Result<()> {
        self.ensure_writable("加入集合")?;
        let collection = self.collections().into_iter().find(|c| c.id == collection_id)
            .ok_or_else(|| anyhow::anyhow!("集合不存在"))?;
        anyhow::ensure!(collection.kind == "manual",
            "智能集合按条件自动收集，不能手动添加");
        anyhow::ensure!(matches!(kind, "scene" | "character" | "world"),
            "集合只能加入场景/人物/设定");
        let sort: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort),0)+10 FROM collection_items WHERE collection_id=?1",
            params![collection_id], |r| r.get(0)).unwrap_or(10);
        self.conn.execute(
            "INSERT OR IGNORE INTO collection_items(collection_id,entity_kind,entity_id,sort) \
             VALUES(?1,?2,?3,?4)",
            params![collection_id, kind, id, sort])?;
        self.touch();
        Ok(())
    }

    pub fn collection_remove(&mut self, collection_id: &str, kind: &str, id: &str) -> Result<()> {
        self.ensure_writable("移出集合")?;
        self.conn.execute(
            "DELETE FROM collection_items WHERE collection_id=?1 \
             AND entity_kind=?2 AND entity_id=?3",
            params![collection_id, kind, id])?;
        self.touch();
        Ok(())
    }

    /// Reorder inside a manual collection. Only `collection_items`
    /// order changes — manuscript position is untouched.
    pub fn collection_reorder(&mut self, collection_id: &str, kind: &str, id: &str,
                              delta: i64) -> Result<()> {
        self.ensure_writable("集合内排序")?;
        let items = self.collection_items(collection_id);
        let Some(pos) = items.iter().position(|i| i.kind == kind && i.id == id)
        else { return Ok(()) };
        let new_pos = pos as i64 + delta;
        if new_pos < 0 || new_pos as usize >= items.len() {
            return Ok(());
        }
        let mut ordered: Vec<(String, String)> =
            items.iter().map(|i| (i.kind.clone(), i.id.clone())).collect();
        ordered.swap(pos, new_pos as usize);
        for (i, (k, eid)) in ordered.iter().enumerate() {
            self.conn.execute(
                "UPDATE collection_items SET sort=?1 WHERE collection_id=?2 \
                 AND entity_kind=?3 AND entity_id=?4",
                params![(i as i64 + 1) * 10, collection_id, k, eid])?;
        }
        self.touch();
        Ok(())
    }

    /// Resolved members: manual = stored order; smart = evaluated
    /// live on every call (no snapshot), manuscript order.
    pub fn collection_items(&self, collection_id: &str) -> Vec<CollectionItem> {
        let Some(collection) = self.collections().into_iter().find(|c| c.id == collection_id)
        else { return Vec::new() };
        if collection.kind == "smart" {
            return self.evaluate_smart(&collection.conditions);
        }
        let mut rows: Vec<(String, String, i64)> = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT entity_kind,entity_id,sort FROM collection_items \
             WHERE collection_id=?1 ORDER BY sort") {
            if let Ok(it) = stmt.query_map(params![collection_id], |r| Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))) {
                rows = it.flatten().collect();
            }
        }
        rows.into_iter().filter_map(|(kind, id, sort)| {
            self.collection_item_for(&kind, &id, sort)
        }).collect()
    }

    fn collection_item_for(&self, kind: &str, id: &str, sort: i64) -> Option<CollectionItem> {
        match kind {
            "scene" => self.all_scenes().into_iter().find(|s| s.id == id).map(|sc| {
                let chapter = self.chapters().into_iter()
                    .find(|c| c.id == sc.chapter_id).map(|c| c.title).unwrap_or_default();
                CollectionItem {
                    kind: kind.into(), id: id.into(), title: sc.title,
                    subtitle: format!("{chapter} · {}", sc.status),
                    chapter_id: sc.chapter_id, sort,
                }
            }),
            "character" => self.characters().into_iter().find(|c| c.id == id).map(|c| {
                CollectionItem { kind: kind.into(), id: id.into(), title: c.name,
                    subtitle: c.identity, chapter_id: String::new(), sort }
            }),
            "world" => self.world_entries().into_iter().find(|e| e.id == id).map(|e| {
                CollectionItem { kind: kind.into(), id: id.into(), title: e.title,
                    subtitle: e.category, chapter_id: String::new(), sort }
            }),
            _ => None,
        }
    }

    /// Per-scene visible check-issue counts (term/translation/
    /// character/world families; ignored issues excluded).
    pub fn scene_check_counts(&self) -> HashMap<String, usize> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut raw: Vec<CheckIssue> = Vec::new();
        raw.extend(self.term_consistency_issues().iter()
            .map(crate::checks::term_issue_to_check));
        raw.extend(self.translation_quality_issues());
        raw.extend(self.character_consistency_issues());
        raw.extend(self.world_conflict_issues());
        for issue in self.visible_issues(raw) {
            if !issue.scene_id.is_empty() {
                *counts.entry(issue.scene_id).or_insert(0) += 1;
            }
        }
        counts
    }

    fn evaluate_smart(&self, conditions: &[SmartCondition]) -> Vec<CollectionItem> {
        struct Candidate {
            kind: String, id: String, title: String, subtitle: String,
            chapter_id: String, status: String, pov: String, label: String,
            location: String, timeline: String, characters: String,
            words: usize, completion: i64, updated_at: i64,
            has_annotation: bool, check_issues: usize,
        }
        let check_counts = if conditions.iter().any(|c| c.field == "check_issues") {
            self.scene_check_counts()
        } else {
            HashMap::new()
        };
        let events = self.timeline_events();
        let all_characters = self.characters();
        let mut candidates: Vec<Candidate> = Vec::new();
        for ch in self.chapters() {
            for sc in self.scenes(&ch.id) {
                let meta = self.entity_meta("scene", &sc.id);
                let body = self.read_scene_body(&sc.id, "zh");
                let words = count_words(&body);
                let mut present = split_name_list(&meta.characters_present);
                for c in &all_characters {
                    if body.contains(&c.name) && !present.contains(&c.name) {
                        present.push(c.name.clone());
                    }
                }
                if !sc.pov.is_empty() && !present.contains(&sc.pov) {
                    present.push(sc.pov.clone());
                }
                let timeline = events.iter().find(|e| e.id == meta.timeline_event_id)
                    .map(|e| e.title.clone()).unwrap_or_default();
                candidates.push(Candidate {
                    kind: "scene".into(), id: sc.id.clone(), title: sc.title.clone(),
                    subtitle: format!("{} · {}", ch.title, sc.status),
                    chapter_id: ch.id.clone(), status: sc.status.clone(),
                    pov: sc.pov.clone(), label: meta.label.clone(),
                    location: sc.location.clone(), timeline,
                    characters: present.join("、"), words,
                    completion: completion_percent(words, meta.target_words,
                        meta.completion_manual),
                    updated_at: sc.updated_at,
                    has_annotation: !self.annotations(&sc.id).is_empty(),
                    check_issues: check_counts.get(&sc.id).copied().unwrap_or(0),
                });
            }
        }
        for c in self.characters() {
            let meta = self.entity_meta("character", &c.id);
            candidates.push(Candidate {
                kind: "character".into(), id: c.id.clone(), title: c.name.clone(),
                subtitle: c.identity.clone(), chapter_id: String::new(),
                status: c.status.clone(), pov: String::new(), label: meta.label,
                location: c.identity.clone(), timeline: String::new(),
                characters: c.name.clone(), words: count_words(&c.background),
                completion: 0, updated_at: c.updated_at,
                has_annotation: false, check_issues: 0,
            });
        }
        for e in self.world_entries() {
            let meta = self.entity_meta("world", &e.id);
            candidates.push(Candidate {
                kind: "world".into(), id: e.id.clone(), title: e.title.clone(),
                subtitle: e.category.clone(), chapter_id: String::new(),
                status: e.status.clone(), pov: String::new(), label: meta.label,
                location: e.category.clone(), timeline: String::new(),
                characters: String::new(), words: count_words(&e.body),
                completion: 0, updated_at: e.updated_at,
                has_annotation: false, check_issues: 0,
            });
        }
        let now = now_secs();
        candidates.into_iter().filter(|cand| {
            conditions.iter().all(|cond| {
                let text_value = match cond.field.as_str() {
                    "status" => Some(cand.status.as_str()),
                    "pov" => Some(cand.pov.as_str()),
                    "label" => Some(cand.label.as_str()),
                    "location" => Some(cand.location.as_str()),
                    "kind" => Some(cand.kind.as_str()),
                    "title" => Some(cand.title.as_str()),
                    "character" => Some(cand.characters.as_str()),
                    "timeline" => Some(cand.timeline.as_str()),
                    _ => None,
                };
                if let Some(text) = text_value {
                    let (a, b) = (text.to_lowercase(), cond.value.trim().to_lowercase());
                    return match cond.op.as_str() {
                        "eq" => a == b,
                        "ne" => a != b,
                        "contains" => a.contains(&b),
                        "not_contains" => !a.contains(&b),
                        "is_true" => !a.is_empty(),
                        "is_false" => a.is_empty(),
                        _ => false,
                    };
                }
                match cond.field.as_str() {
                    "has_annotation" => match cond.op.as_str() {
                        "is_false" | "ne" => !cand.has_annotation,
                        _ => cand.has_annotation,
                    },
                    "word_count" | "completion" | "check_issues"
                    | "updated_within_days" => {
                        let actual = match cond.field.as_str() {
                            "word_count" => cand.words as f64,
                            "completion" => cand.completion as f64,
                            "check_issues" => cand.check_issues as f64,
                            _ => ((now - cand.updated_at).max(0) as f64) / 86_400.0,
                        };
                        if cond.op == "between" {
                            let parts: Vec<f64> = cond.value.split('-')
                                .filter_map(|p| p.trim().parse().ok()).collect();
                            return parts.len() == 2
                                && actual >= parts[0] && actual <= parts[1];
                        }
                        if cond.op == "is_true" { return actual > 0.0; }
                        if cond.op == "is_false" { return actual == 0.0; }
                        let Ok(target) = cond.value.trim().parse::<f64>() else {
                            return false;
                        };
                        match cond.op.as_str() {
                            "eq" => actual == target,
                            "ne" => actual != target,
                            "gt" => actual > target,
                            "gte" | "within_days" => {
                                if cond.field == "updated_within_days" {
                                    actual <= target
                                } else {
                                    actual >= target
                                }
                            }
                            "lt" => actual < target,
                            "lte" => actual <= target,
                            _ => false,
                        }
                    }
                    _ => false,
                }
            })
        }).enumerate().map(|(i, cand)| CollectionItem {
            kind: cand.kind, id: cand.id, title: cand.title,
            subtitle: cand.subtitle, chapter_id: cand.chapter_id,
            sort: (i as i64 + 1) * 10,
        }).collect()
    }

    /// Scene ids of a collection in export order. `collection_order`
    /// keeps manual-collection order (smart collections evaluate in
    /// manuscript order anyway); otherwise manuscript order.
    /// compile_include=0 scenes are always excluded from export.
    pub fn collection_export_scene_ids(&self, collection_id: &str,
                                       collection_order: bool) -> Vec<String> {
        let excluded = self.compile_excluded_scene_ids();
        let mut ids: Vec<String> = self.collection_items(collection_id).into_iter()
            .filter(|i| i.kind == "scene" && !excluded.contains(&i.id))
            .map(|i| i.id).collect();
        if !collection_order {
            let order: HashMap<String, usize> = self.all_scenes().iter()
                .enumerate().map(|(i, s)| (s.id.clone(), i)).collect();
            ids.sort_by_key(|id| order.get(id).copied().unwrap_or(usize::MAX));
        }
        ids
    }

    // ---- custom fields (R-03) ----

    pub fn custom_field_defs(&self) -> Vec<CustomFieldDef> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,name,field_type,options,applies_to,sort FROM custom_field_defs \
             ORDER BY sort, name") else { return Vec::new() };
        match stmt.query_map([], |r| Ok(CustomFieldDef {
            id: r.get(0)?, name: r.get(1)?, field_type: r.get(2)?,
            options: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
            applies_to: r.get(4)?, sort: r.get(5)?,
        })) {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn add_custom_field(&mut self, name: &str, field_type: &str,
                            options: &[String], applies_to: &str)
        -> Result<CustomFieldDef> {
        self.ensure_writable("新建自定义字段")?;
        anyhow::ensure!(!name.trim().is_empty(), "字段名不能为空");
        anyhow::ensure!(CUSTOM_FIELD_TYPES.iter().any(|(k, _)| *k == field_type),
            "未知字段类型: {field_type}");
        if matches!(field_type, "select" | "multi") {
            anyhow::ensure!(!options.is_empty(), "下拉/多选字段需要至少一个选项");
        }
        let sort: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort),0)+10 FROM custom_field_defs", [], |r| r.get(0))
            .unwrap_or(10);
        let def = CustomFieldDef {
            id: new_id("field"), name: name.trim().into(),
            field_type: field_type.into(), options: options.to_vec(),
            applies_to: if applies_to.is_empty() { "all".into() } else { applies_to.into() },
            sort,
        };
        self.conn.execute(
            "INSERT INTO custom_field_defs(id,name,field_type,options,applies_to,sort,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![def.id, def.name, def.field_type,
                serde_json::to_string(&def.options)?, def.applies_to, def.sort, now_secs()])?;
        self.touch();
        Ok(def)
    }

    pub fn delete_custom_field(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除自定义字段")?;
        self.conn.execute(
            "DELETE FROM custom_field_values WHERE field_id=?1", params![id])?;
        let n = self.conn.execute(
            "DELETE FROM custom_field_defs WHERE id=?1", params![id])?;
        anyhow::ensure!(n > 0, "自定义字段不存在");
        self.touch();
        Ok(())
    }

    pub fn custom_field_value(&self, field_id: &str, kind: &str, id: &str) -> String {
        self.conn.query_row(
            "SELECT value FROM custom_field_values \
             WHERE field_id=?1 AND entity_kind=?2 AND entity_id=?3",
            params![field_id, kind, id], |r| r.get::<_, String>(0))
            .unwrap_or_default()
    }

    pub fn set_custom_field_value(&mut self, field_id: &str, kind: &str, id: &str,
                                  value: &str) -> Result<()> {
        self.ensure_writable("保存自定义字段值")?;
        let def = self.custom_field_defs().into_iter().find(|d| d.id == field_id)
            .ok_or_else(|| anyhow::anyhow!("自定义字段不存在"))?;
        anyhow::ensure!(def.applies_to == "all" || def.applies_to == kind,
            "字段「{}」不适用于 {kind}", def.name);
        validate_custom_value(&def, value)?;
        self.conn.execute(
            "INSERT INTO custom_field_values(field_id,entity_kind,entity_id,value,updated_at) \
             VALUES(?1,?2,?3,?4,?5) ON CONFLICT(field_id,entity_kind,entity_id) \
             DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
            params![field_id, kind, id, value.trim(), now_secs()])?;
        self.touch();
        Ok(())
    }

    // ---- Outliner (R-07) ----

    /// Chapter + scene rows in manuscript order, all columns filled
    /// from the same source data Binder/Dashboard read.
    pub fn outliner_rows(&self) -> Vec<OutlinerRow> {
        let check_counts = self.scene_check_counts();
        let events = self.timeline_events();
        let characters = self.characters();
        let mut rows = Vec::new();
        for ch in self.chapters() {
            let scenes = self.scenes(&ch.id);
            let ch_meta = self.entity_meta("chapter", &ch.id);
            let mut ch_words = 0usize;
            let mut ch_target = 0i64;
            let mut ch_issues = 0usize;
            let mut ch_compile = true;
            let mut scene_rows = Vec::new();
            for sc in &scenes {
                let meta = self.entity_meta("scene", &sc.id);
                let body = self.read_scene_body(&sc.id, "zh");
                let words = count_words(&body);
                let mut present = split_name_list(&meta.characters_present);
                for c in &characters {
                    if body.contains(&c.name) && !present.contains(&c.name) {
                        present.push(c.name.clone());
                    }
                }
                let issues = check_counts.get(&sc.id).copied().unwrap_or(0);
                ch_words += words;
                ch_target += meta.target_words;
                ch_issues += issues;
                ch_compile = ch_compile && meta.compile_include;
                scene_rows.push(OutlinerRow {
                    kind: "scene".into(), id: sc.id.clone(),
                    chapter_id: ch.id.clone(), chapter_title: ch.title.clone(),
                    title: sc.title.clone(), status: sc.status.clone(),
                    label: meta.label.clone(), label_color: meta.label_color.clone(),
                    pov: sc.pov.clone(), location: sc.location.clone(),
                    timeline: events.iter().find(|e| e.id == meta.timeline_event_id)
                        .map(|e| e.title.clone()).unwrap_or_default(),
                    characters: present.join("、"), words,
                    target_words: meta.target_words,
                    completion: completion_percent(words, meta.target_words,
                        meta.completion_manual),
                    updated_at: sc.updated_at,
                    compile_include: meta.compile_include,
                    check_issues: issues,
                });
            }
            rows.push(OutlinerRow {
                kind: "chapter".into(), id: ch.id.clone(),
                chapter_id: ch.id.clone(), chapter_title: ch.title.clone(),
                title: ch.title.clone(), status: ch.status.clone(),
                label: ch_meta.label, label_color: ch_meta.label_color,
                words: ch_words, target_words: ch_target,
                completion: completion_percent(ch_words, ch_target, -1),
                updated_at: ch.updated_at, compile_include: ch_compile,
                check_issues: ch_issues, ..Default::default()
            });
            rows.extend(scene_rows);
        }
        rows
    }

    pub fn outliner_config(&self) -> OutlinerConfig {
        self.project_config_get("outliner_config")
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default()
    }

    pub fn save_outliner_config(&mut self, cfg: &OutlinerConfig) -> Result<()> {
        self.ensure_writable("保存 Outliner 配置")?;
        self.project_config_set("outliner_config", &serde_json::to_string(cfg)?)
    }

    /// Export the current (filtered/sorted) table to Exports/.
    pub fn export_outliner_table(&mut self, rows: &[OutlinerRow],
                                 visible_cols: &[String], format: &str)
        -> Result<PathBuf> {
        self.ensure_writable("导出 Outliner 表格")?;
        let cols: Vec<(&str, &str)> = OUTLINER_COLUMNS.iter()
            .filter(|(k, _, _)| visible_cols.is_empty()
                || visible_cols.iter().any(|v| v == k))
            .map(|(k, label, _)| (*k, *label)).collect();
        let ext = if format == "md" { "md" } else { "csv" };
        let mut out = String::new();
        if ext == "csv" {
            let esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
            out.push_str(&cols.iter().map(|(_, l)| esc(l)).collect::<Vec<_>>().join(","));
            out.push('\n');
            for row in rows {
                out.push_str(&cols.iter().map(|(k, _)| esc(&row.cell(k)))
                    .collect::<Vec<_>>().join(","));
                out.push('\n');
            }
        } else {
            out.push_str(&format!("# Outliner · {}\n\n", self.meta.name));
            out.push_str(&format!("| {} |\n", cols.iter().map(|(_, l)| *l)
                .collect::<Vec<_>>().join(" | ")));
            out.push_str(&format!("|{}|\n", cols.iter().map(|_| "---")
                .collect::<Vec<_>>().join("|")));
            for row in rows {
                out.push_str(&format!("| {} |\n", cols.iter()
                    .map(|(k, _)| row.cell(k).replace('|', "\\|").replace('\n', " "))
                    .collect::<Vec<_>>().join(" | ")));
            }
        }
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("outliner-{}.{ext}", now_secs()));
        atomic_write(&path, out.as_bytes())?;
        self.log_activity(&format!("导出 Outliner 表格（{ext}，{} 行）", rows.len()));
        Ok(path)
    }

    /// Save current Outliner filters as a smart collection.
    pub fn save_outliner_as_collection(&mut self, name: &str, q: &OutlinerQuery)
        -> Result<Collection> {
        self.ensure_writable("保存 Outliner 视图为集合")?;
        let mut conditions = Vec::new();
        let mut add = |field: &str, value: &str| {
            if !value.is_empty() {
                conditions.push(SmartCondition {
                    field: field.into(), op: "eq".into(), value: value.into(),
                });
            }
        };
        add("status", &q.filter_status);
        add("pov", &q.filter_pov);
        add("label", &q.filter_label);
        add("kind", &q.filter_kind);
        if !q.filter_text.is_empty() {
            conditions.push(SmartCondition {
                field: "title".into(), op: "contains".into(),
                value: q.filter_text.clone(),
            });
        }
        self.create_collection(name, "smart", &conditions)
    }

    /// Inline Outliner edit for one scene (title/status/pov/label/
    /// target words); Binder/Dashboard read the same rows.
    pub fn outliner_edit_scene(&mut self, scene_id: &str, title: &str, status: &str,
                               pov: &str, label: &str, target_words: i64) -> Result<()> {
        self.ensure_writable("Outliner 行内编辑")?;
        anyhow::ensure!(target_words >= 0, "目标字数不能为负");
        if !title.trim().is_empty() {
            self.conn.execute(
                "UPDATE scenes SET title=?1 WHERE id=?2", params![title.trim(), scene_id])?;
        }
        let mut meta = self.entity_meta("scene", scene_id);
        meta.status = status.into();
        meta.pov = pov.into();
        meta.label = label.into();
        meta.target_words = target_words;
        self.save_entity_meta(&meta)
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

    fn project_with_scenes(tag: &str, scenes: usize) -> (PathBuf, Project, String, Vec<String>) {
        let root = temp_root(tag);
        let mut p = Project::create(&root, "结构书", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let mut ids = Vec::new();
        for i in 0..scenes {
            let sc = p.add_scene(&ch.id, &format!("场景{}", i + 1)).unwrap();
            p.write_scene_body(&sc.id, "zh", &format!("第{}个场景的正文，林晚舟在雾港。", i + 1))
                .unwrap();
            ids.push(sc.id);
        }
        (root, p, ch.id, ids)
    }

    #[test]
    fn migration_backup_before_ddl_and_rollback() {
        // Build a project, then strip the v0.8 tables/columns back
        // to a v0.7.1-shaped schema; reopening must snapshot BEFORE
        // migrating (backup has no structure tables), migrate, keep
        // Markdown byte-identical, and be idempotent on reopen.
        let (root, p, _ch, ids) = project_with_scenes("mig-backup", 2);
        let dir = p.dir.clone();
        let body_before = std::fs::read(dir.join(format!("Manuscript/Chinese/{}.md", ids[0])))
            .unwrap();
        drop(p);
        {
            let conn = Connection::open(dir.join("project.db")).unwrap();
            conn.execute_batch(
                "DROP TABLE binder_folders; DROP TABLE binder_items; \
                 DROP TABLE binder_state; DROP TABLE collections; \
                 DROP TABLE collection_items; DROP TABLE custom_field_defs; \
                 DROP TABLE custom_field_values; DROP TABLE bulk_undo_log;")
                .unwrap();
        }
        let backups_before = std::fs::read_dir(dir.join("backups")).unwrap().count();
        let p = Project::open(&dir).unwrap();
        let backup = p.migration_backup.clone().expect("migration backup made");
        assert!(backup.exists());
        assert!(p.integrity_note.contains("迁移前备份"), "{}", p.integrity_note);
        // Backup predates DDL: no structure tables, old data present.
        {
            let conn = Connection::open_with_flags(
                &backup, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            let tables = table_names(&conn).unwrap();
            assert!(!tables.iter().any(|t| t == "binder_folders"),
                "backup must predate migration DDL");
            let n: i64 = conn.query_row("SELECT COUNT(*) FROM scenes", [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 2);
        }
        assert_eq!(crate::store::check_db_file(&backup).unwrap(), "ok");
        assert_eq!(p.all_scenes().len(), 2);
        assert_eq!(
            std::fs::read(dir.join(format!("Manuscript/Chinese/{}.md", ids[0]))).unwrap(),
            body_before, "Markdown byte-identical after migration");
        // Defaults for new fields, no error.
        let meta = p.entity_meta("scene", &ids[0]);
        assert!(meta.compile_include && meta.synopsis.is_empty() && meta.target_words == 0);
        drop(p);
        // Idempotent reopen: no second migration backup.
        let p2 = Project::open(&dir).unwrap();
        assert!(p2.migration_backup.is_none());
        let backups_after = std::fs::read_dir(dir.join("backups")).unwrap().count();
        assert_eq!(backups_after, backups_before + 1);
        drop(p2);
        // Rollback: copy the pre-migration backup back over the db;
        // the project opens (and re-migrates) with data intact.
        for suffix in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(dir.join(format!("project.db{suffix}")));
        }
        std::fs::copy(&backup, dir.join("project.db")).unwrap();
        let p3 = Project::open(&dir).unwrap();
        assert_eq!(p3.all_scenes().len(), 2);
        assert_eq!(p3.read_scene_body(&ids[0], "zh"), "第1个场景的正文，林晚舟在雾港。");
        assert!(p3.migration_backup.is_some(), "rollback re-migrates with a fresh backup");
        drop(p3);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn binder_folders_nested_delete_returns_entries_to_root() {
        let (root, mut p, _ch, _ids) = project_with_scenes("binder-folders", 1);
        let mut c = Character { name: "林晚舟".into(), ..Default::default() };
        p.save_character(&mut c).unwrap();
        let outer = p.create_binder_folder("characters", "", "主角组").unwrap();
        let inner = p.create_binder_folder("characters", &outer.id, "核心").unwrap();
        p.rename_binder_folder(&inner.id, "核心人物").unwrap();
        p.assign_binder_folder("character", &c.id, "characters", &inner.id).unwrap();
        let entry = p.binder_entries().into_iter()
            .find(|e| e.kind == "character").unwrap();
        assert_eq!(entry.folder_id, inner.id);
        // Wrong-group folder rejected.
        let ms_folder = p.create_binder_folder("manuscript", "", "手稿夹").unwrap();
        assert!(p.assign_binder_folder("character", &c.id, "characters", &ms_folder.id)
            .is_err());
        // Collapse persists.
        p.set_binder_collapsed(&format!("folder:{}", outer.id), true).unwrap();
        p.set_binder_collapsed("group:characters", true).unwrap();
        assert!(p.binder_folders().iter().find(|f| f.id == outer.id).unwrap().collapsed);
        assert!(p.binder_collapsed("group:characters"));
        // Deleting outer removes descendant folders, entity returns
        // to group root and is not deleted.
        p.delete_binder_folder(&outer.id).unwrap();
        assert!(p.binder_folders().iter().all(|f| f.group != "characters"));
        assert_eq!(p.characters().len(), 1);
        let entry = p.binder_entries().into_iter()
            .find(|e| e.kind == "character").unwrap();
        assert_eq!(entry.folder_id, "");
        // Research files + knowledge + trash appear as entries.
        std::fs::write(p.dir.join("Research/笔记.md"), "研究笔记内容").unwrap();
        let entries = p.binder_entries();
        assert!(entries.iter().any(|e| e.kind == "research" && e.id == "笔记.md"));
        assert!(entries.iter().any(|e| e.kind == "knowledge"));
        assert!(entries.iter().any(|e| e.kind == "plot_scene"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn binder_chapter_drag_export_order_follows() {
        let root = temp_root("binder-drag");
        let mut p = Project::create(&root, "顺序书", "", "中文", 0).unwrap();
        let mut chapter_ids = Vec::new();
        for (title, body) in [("甲章", "甲正文"), ("乙章", "乙正文"), ("丙章", "丙正文")] {
            let ch = p.add_chapter(title).unwrap();
            let sc = p.add_scene(&ch.id, "景").unwrap();
            p.write_scene_body(&sc.id, "zh", body).unwrap();
            chapter_ids.push(ch.id);
        }
        // Drag 丙章 to the front via the Binder drop path.
        p.binder_drop_on_entry(
            ("chapter", &chapter_ids[2], "manuscript"),
            ("chapter", &chapter_ids[0], "manuscript")).unwrap();
        let titles: Vec<String> = p.chapters().iter().map(|c| c.title.clone()).collect();
        assert_eq!(titles, ["丙章", "甲章", "乙章"]);
        let out = p.export_book("md").unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.find("丙正文").unwrap() < text.find("甲正文").unwrap());
        assert!(text.find("甲正文").unwrap() < text.find("乙正文").unwrap());
        // Scene drag across chapters via Binder.
        let scene_id = p.scenes(&chapter_ids[0]).remove(0).id;
        p.binder_drop_on_entry(
            ("scene", &scene_id, "manuscript"),
            ("chapter", &chapter_ids[1], "manuscript")).unwrap();
        assert!(p.scenes(&chapter_ids[0]).is_empty());
        assert_eq!(p.scenes(&chapter_ids[1]).len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn binder_move_100_scenes_references_intact() {
        let (root, mut p, ch1, ids) = project_with_scenes("binder-100", 100);
        let ch2 = p.add_chapter("第二章").unwrap();
        // References: dependency chain + annotation + collection + meta.
        for w in ids.windows(2) {
            p.add_scene_dep(&w[0], &w[1], "前置", "").unwrap();
        }
        p.add_annotation(&ids[0], "zh", 0, 3, "批注").unwrap();
        let col = p.create_collection("全集", "manual", &[]).unwrap();
        for id in &ids {
            p.collection_add(&col.id, "scene", id).unwrap();
        }
        let mut meta = p.entity_meta("scene", &ids[42]);
        meta.synopsis = "关键场景".into();
        meta.label = "高潮".into();
        p.save_entity_meta(&meta).unwrap();
        // Move every scene to chapter 2 (reverse order).
        for id in ids.iter().rev() {
            p.move_scene_to(id, &ch2.id, 0).unwrap();
        }
        assert!(p.scenes(&ch1).is_empty());
        assert_eq!(p.scenes(&ch2.id).len(), 100);
        assert_eq!(p.scene_deps().len(), 99, "dependencies keep scene ids");
        assert_eq!(p.annotations(&ids[0]).len(), 1);
        assert_eq!(p.collection_items(&col.id).len(), 100);
        assert_eq!(p.entity_meta("scene", &ids[42]).synopsis, "关键场景");
        for (i, id) in ids.iter().enumerate() {
            assert!(p.read_scene_body(id, "zh")
                .contains(&format!("第{}个场景", i + 1)));
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn collections_manual_order_and_smart_auto_update() {
        let (root, mut p, ch, ids) = project_with_scenes("collections", 3);
        // Manual: reorder inside collection must not change scenes.sort.
        let manual = p.create_collection("手动集", "manual", &[]).unwrap();
        for id in &ids {
            p.collection_add(&manual.id, "scene", id).unwrap();
        }
        let sorts_before: Vec<i64> = p.scenes(&ch).iter().map(|s| s.sort).collect();
        p.collection_reorder(&manual.id, "scene", &ids[2], -1).unwrap();
        p.collection_reorder(&manual.id, "scene", &ids[2], -1).unwrap();
        let items = p.collection_items(&manual.id);
        assert_eq!(items[0].id, ids[2]);
        let sorts_after: Vec<i64> = p.scenes(&ch).iter().map(|s| s.sort).collect();
        assert_eq!(sorts_before, sorts_after, "collection order != manuscript order");
        p.collection_remove(&manual.id, "scene", &ids[2]).unwrap();
        assert_eq!(p.collection_items(&manual.id).len(), 2);
        p.rename_collection(&manual.id, "改名集").unwrap();
        assert_eq!(p.collections()[0].name, "改名集");

        // Smart: POV=林晚舟 AND status!=Final auto-updates.
        for (i, id) in ids.iter().enumerate() {
            let mut meta = p.entity_meta("scene", id);
            meta.pov = if i < 2 { "林晚舟".into() } else { "老陈".into() };
            meta.status = "Draft".into();
            p.save_entity_meta(&meta).unwrap();
        }
        let smart = p.create_collection("林晚舟未完成", "smart", &[
            SmartCondition { field: "pov".into(), op: "eq".into(), value: "林晚舟".into() },
            SmartCondition { field: "status".into(), op: "ne".into(), value: "Final".into() },
        ]).unwrap();
        assert_eq!(p.collection_items(&smart.id).len(), 2);
        // Finish one -> drops out; change POV of third -> joins.
        let mut meta = p.entity_meta("scene", &ids[0]);
        meta.status = "Final".into();
        p.save_entity_meta(&meta).unwrap();
        assert_eq!(p.collection_items(&smart.id).len(), 1);
        let mut meta = p.entity_meta("scene", &ids[2]);
        meta.pov = "林晚舟".into();
        p.save_entity_meta(&meta).unwrap();
        let items = p.collection_items(&smart.id);
        assert_eq!(items.len(), 2);
        assert!(items.iter().any(|i| i.id == ids[2]));
        // Other dimensions: word_count between, has_annotation,
        // updated_within_days, character present, label, location.
        p.add_annotation(&ids[1], "zh", 0, 3, "注").unwrap();
        let mut meta = p.entity_meta("scene", &ids[1]);
        meta.label = "伏笔".into();
        meta.location = "防波堤".into();
        p.save_entity_meta(&meta).unwrap();
        for (field, op, value, expect) in [
            ("has_annotation", "is_true", "", 1),
            ("label", "eq", "伏笔", 1),
            ("location", "contains", "防波", 1),
            ("character", "contains", "林晚舟", 3),
            ("word_count", "between", "1-1000", 3),
            ("updated_within_days", "within_days", "7", 3),
            ("completion", "gte", "0", 3),
            ("kind", "eq", "scene", 3),
        ] {
            let c = p.create_collection("维度", "smart", &[SmartCondition {
                field: field.into(), op: op.into(), value: value.into(),
            }]).unwrap();
            assert_eq!(p.collection_items(&c.id).len(), expect,
                "{field} {op} {value}");
            p.delete_collection(&c.id).unwrap();
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn bulk_50_undo_restores_all() {
        let (root, mut p, _ch, ids) = project_with_scenes("bulk-50", 50);
        let entries: Vec<(String, String)> =
            ids.iter().map(|id| ("scene".into(), id.clone())).collect();
        let change = BulkChange {
            status: Some("Revised".into()),
            label: Some("批量".into()),
            pov: Some("沈雾".into()),
            compile_include: Some(false),
            ..Default::default()
        };
        assert_eq!(p.bulk_update_meta(&entries, &change).unwrap(), 50);
        assert!(ids.iter().all(|id| {
            let m = p.entity_meta("scene", id);
            m.status == "Revised" && m.label == "批量" && m.pov == "沈雾"
                && !m.compile_include
        }));
        assert!(p.bulk_undo_description().unwrap().contains("50"));
        let msg = p.undo_last_bulk().unwrap();
        assert!(msg.contains("恢复 50"), "{msg}");
        assert!(ids.iter().all(|id| {
            let m = p.entity_meta("scene", id);
            m.status == "Draft" && m.label.is_empty() && m.pov.is_empty()
                && m.compile_include
        }), "one undo restores all 50");
        assert!(p.undo_last_bulk().is_err(), "nothing left to undo");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn custom_fields_validation_and_persistence() {
        let (root, mut p, _ch, ids) = project_with_scenes("custom-fields", 1);
        let num = p.add_custom_field("幕次", "number", &[], "scene").unwrap();
        let date = p.add_custom_field("故事日期", "date", &[], "scene").unwrap();
        let sel = p.add_custom_field("天气", "select",
            &["晴".into(), "雾".into()], "scene").unwrap();
        let multi = p.add_custom_field("母题", "multi",
            &["信".into(), "潮汐".into(), "灯塔".into()], "all").unwrap();
        let text = p.add_custom_field("备注2", "text", &[], "character").unwrap();
        p.set_custom_field_value(&num.id, "scene", &ids[0], "2.5").unwrap();
        assert!(p.set_custom_field_value(&num.id, "scene", &ids[0], "abc").is_err());
        p.set_custom_field_value(&date.id, "scene", &ids[0], "2024-02-29").unwrap();
        assert!(p.set_custom_field_value(&date.id, "scene", &ids[0], "2023-02-29").is_err());
        assert!(p.set_custom_field_value(&date.id, "scene", &ids[0], "2024/02/29").is_err());
        p.set_custom_field_value(&sel.id, "scene", &ids[0], "雾").unwrap();
        assert!(p.set_custom_field_value(&sel.id, "scene", &ids[0], "雪").is_err());
        p.set_custom_field_value(&multi.id, "scene", &ids[0], "信、灯塔").unwrap();
        assert!(p.set_custom_field_value(&multi.id, "scene", &ids[0], "信、雪").is_err());
        // applies_to enforced; empty clears.
        assert!(p.set_custom_field_value(&text.id, "scene", &ids[0], "x").is_err());
        p.set_custom_field_value(&num.id, "scene", &ids[0], "").unwrap();
        assert_eq!(p.custom_field_value(&num.id, "scene", &ids[0]), "");
        assert_eq!(p.custom_field_value(&sel.id, "scene", &ids[0]), "雾");
        // Select without options rejected; delete removes values.
        assert!(p.add_custom_field("坏字段", "select", &[], "scene").is_err());
        p.delete_custom_field(&sel.id).unwrap();
        assert_eq!(p.custom_field_value(&sel.id, "scene", &ids[0]), "");
        // Status list customisable.
        assert_eq!(p.status_list(), DEFAULT_STATUSES);
        p.add_status("校对中").unwrap();
        assert!(p.status_list().contains(&"校对中".to_string()));
        p.remove_status("校对中").unwrap();
        assert_eq!(p.status_list(), DEFAULT_STATUSES);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn compile_include_and_collection_export_scope() {
        let root = temp_root("export-scope");
        let mut p = Project::create(&root, "导出书", "", "中文", 0).unwrap();
        let ch1 = p.add_chapter("一章").unwrap();
        let ch2 = p.add_chapter("二章").unwrap();
        let mut ids = Vec::new();
        for (ch, body) in [(&ch1, "甲一正文"), (&ch1, "甲二正文"), (&ch2, "乙一正文")] {
            let sc = p.add_scene(&ch.id, "景").unwrap();
            p.write_scene_body(&sc.id, "zh", body).unwrap();
            ids.push(sc.id);
        }
        // compile_include=0 excluded from whole-book export + preview.
        let mut meta = p.entity_meta("scene", &ids[1]);
        meta.compile_include = false;
        p.save_entity_meta(&meta).unwrap();
        let out = p.export_book("md").unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.contains("甲一正文") && text.contains("乙一正文"));
        assert!(!text.contains("甲二正文"), "compile-excluded scene leaked");
        let preview = p.export_preview(&crate::export::ExportOptions::default());
        assert_eq!(preview.scene_count, 2);
        let doc = p.assemble_book();
        let doc_text: String = doc.chapters.iter().flat_map(|c| c.blocks.iter())
            .map(|b| match b { crate::export::model::Block::Para(t) => t.clone(), _ => String::new() })
            .collect();
        assert!(!doc_text.contains("甲二正文"));
        // Collection scope: only members, collection order honoured.
        let col = p.create_collection("选集", "manual", &[]).unwrap();
        p.collection_add(&col.id, "scene", &ids[2]).unwrap();
        p.collection_add(&col.id, "scene", &ids[0]).unwrap();
        p.collection_add(&col.id, "scene", &ids[1]).unwrap(); // excluded anyway
        let scope = p.collection_export_scene_ids(&col.id, true);
        assert_eq!(scope, vec![ids[2].clone(), ids[0].clone()]);
        let out = p.export_book_scoped("md", Some(&scope), true).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.find("乙一正文").unwrap() < text.find("甲一正文").unwrap(),
            "collection order preserved: {text}");
        assert!(!text.contains("甲二正文"));
        // Manuscript order option flips it back.
        let scope2 = p.collection_export_scene_ids(&col.id, false);
        assert_eq!(scope2, vec![ids[0].clone(), ids[2].clone()]);
        let out = p.export_book_scoped("md", Some(&scope2), false).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.find("甲一正文").unwrap() < text.find("乙一正文").unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn outliner_sort_filter_group_export() {
        let (root, mut p, _ch, ids) = project_with_scenes("outliner", 3);
        for (i, id) in ids.iter().enumerate() {
            let mut meta = p.entity_meta("scene", id);
            meta.status = ["Draft", "Final", "Draft"][i].into();
            meta.pov = ["林晚舟", "老陈", "林晚舟"][i].into();
            meta.label = ["伏笔", "", "伏笔"][i].into();
            meta.target_words = 100;
            p.save_entity_meta(&meta).unwrap();
        }
        let rows = p.outliner_rows();
        assert_eq!(rows.len(), 4, "1 chapter + 3 scenes");
        assert_eq!(rows[0].kind, "chapter");
        assert!(rows[1].completion > 0 && rows[1].target_words == 100);
        // Filter status+kind.
        let q = OutlinerQuery {
            filter_kind: "scene".into(), filter_status: "Draft".into(),
            ..Default::default()
        };
        let filtered = apply_outliner_query(&rows, &q);
        assert_eq!(filtered.len(), 2);
        // Sort by status desc, group keys.
        let q = OutlinerQuery {
            filter_kind: "scene".into(), sort_col: "status".into(),
            sort_desc: true, group_by: "pov".into(), ..Default::default()
        };
        let sorted = apply_outliner_query(&rows, &q);
        assert_eq!(sorted[0].status, "Final");
        assert_eq!(sorted[0].group_key("pov"), "老陈");
        assert_eq!(sorted[0].group_key("chapter"), "第一章");
        // Inline edit reflects immediately in rows + binder.
        p.outliner_edit_scene(&ids[0], "改名场景", "Revised", "沈雾", "高潮", 500).unwrap();
        let rows = p.outliner_rows();
        let row = rows.iter().find(|r| r.id == ids[0]).unwrap();
        assert_eq!((row.title.as_str(), row.status.as_str(), row.pov.as_str(),
                    row.label.as_str(), row.target_words),
                   ("改名场景", "Revised", "沈雾", "高潮", 500));
        let entry = p.binder_entries().into_iter()
            .find(|e| e.kind == "scene" && e.id == ids[0]).unwrap();
        assert_eq!(entry.status, "Revised");
        assert_eq!(entry.label, "高潮");
        // CSV + MD export to Exports/.
        let visible: Vec<String> = OUTLINER_COLUMNS.iter().map(|(k, _, _)| k.to_string())
            .collect();
        let csv = p.export_outliner_table(&rows, &visible, "csv").unwrap();
        let csv_text = std::fs::read_to_string(&csv).unwrap();
        assert!(csv_text.contains("标题") && csv_text.contains("改名场景"));
        assert!(csv.starts_with(p.dir.join("Exports")));
        let md = p.export_outliner_table(&rows, &visible, "md").unwrap();
        assert!(std::fs::read_to_string(&md).unwrap().contains("| 标题 |"));
        // Config persistence + save-as-collection.
        let mut cfg = p.outliner_config();
        cfg.hidden_cols = vec!["timeline".into()];
        cfg.col_widths.insert("title".into(), 260.0);
        p.save_outliner_config(&cfg).unwrap();
        assert_eq!(p.outliner_config().col_widths["title"], 260.0);
        let col = p.save_outliner_as_collection("草稿集", &OutlinerQuery {
            filter_status: "Draft".into(), filter_kind: "scene".into(),
            ..Default::default()
        }).unwrap();
        assert_eq!(p.collection_items(&col.id).len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn read_only_rejects_all_structure_writes() {
        let (root, mut p, _ch, ids) = project_with_scenes("structure-ro", 2);
        let col = p.create_collection("集", "manual", &[]).unwrap();
        let field = p.add_custom_field("字段", "text", &[], "scene").unwrap();
        let dir = p.dir.clone();
        let mut ro = Project::open_read_only(&dir).unwrap();
        // Reads work.
        assert!(!ro.binder_entries().is_empty());
        assert_eq!(ro.collections().len(), 1);
        assert_eq!(ro.outliner_rows().len(), 3);
        let entries = vec![("scene".to_string(), ids[0].clone())];
        let errors = [
            ro.create_binder_folder("manuscript", "", "夹").unwrap_err(),
            ro.assign_binder_folder("scene", &ids[0], "manuscript", "").unwrap_err(),
            ro.set_binder_collapsed("group:manuscript", true).unwrap_err(),
            ro.create_collection("x", "manual", &[]).unwrap_err(),
            ro.collection_add(&col.id, "scene", &ids[0]).unwrap_err(),
            ro.bulk_update_meta(&entries, &BulkChange {
                status: Some("Final".into()), ..Default::default() }).unwrap_err(),
            ro.undo_last_bulk().unwrap_err(),
            ro.add_custom_field("y", "text", &[], "scene").unwrap_err(),
            ro.set_custom_field_value(&field.id, "scene", &ids[0], "v").unwrap_err(),
            ro.save_outliner_config(&OutlinerConfig::default()).unwrap_err(),
            ro.export_outliner_table(&[], &[], "csv").unwrap_err(),
            ro.outliner_edit_scene(&ids[0], "t", "Draft", "", "", 0).unwrap_err(),
            ro.add_status("新状态").unwrap_err(),
            ro.bulk_delete_entries(&[("scene".into(), ids[0].clone(),
                "manuscript".into())]).unwrap_err(),
        ];
        for err in errors {
            assert!(err.to_string().contains("只读"), "{err}");
        }
        let mut meta = ro.entity_meta("scene", &ids[0]);
        meta.label = "x".into();
        assert!(ro.save_entity_meta(&meta).unwrap_err().to_string().contains("只读"));
        drop(ro);
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn migration_v071_sample_opens_with_pre_migration_backup() {
        // Hand-built v0.7.1-shaped project: the 19 tables v0.7.1
        // created, none of the v0.8 structure tables/columns.
        let root = temp_root("migration-v071");
        let dir = root.join("Projects").join("v071-book");
        std::fs::create_dir_all(dir.join("Manuscript/Chinese")).unwrap();
        std::fs::create_dir_all(dir.join("Research")).unwrap();
        let body = "v0.7.1 的正文，迁移后逐字节不变。\n";
        std::fs::write(dir.join("Manuscript/Chinese/sc-71.md"), body).unwrap();
        std::fs::write(dir.join("project.json"), serde_json::json!({
            "id": "proj-71", "name": "旧版书", "description": "",
            "language": "中文", "status": "Drafting", "target_words": 0,
            "created_at": 1700000000, "updated_at": 1700000000,
        }).to_string()).unwrap();
        {
            let conn = Connection::open(dir.join("project.db")).unwrap();
            conn.execute_batch(
                "CREATE TABLE chapters(id TEXT PRIMARY KEY, title TEXT NOT NULL, sort INTEGER NOT NULL, status TEXT NOT NULL DEFAULT 'Draft', updated_at INTEGER NOT NULL);
                 CREATE TABLE scenes(id TEXT PRIMARY KEY, chapter_id TEXT NOT NULL, title TEXT NOT NULL, sort INTEGER NOT NULL, status TEXT NOT NULL DEFAULT 'Draft', pov TEXT NOT NULL DEFAULT '', location TEXT NOT NULL DEFAULT '', conflict TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE characters(id TEXT PRIMARY KEY, name TEXT NOT NULL, aliases TEXT NOT NULL DEFAULT '', age TEXT NOT NULL DEFAULT '', appearance TEXT NOT NULL DEFAULT '', personality TEXT NOT NULL DEFAULT '', background TEXT NOT NULL DEFAULT '', identity TEXT NOT NULL DEFAULT '', goal TEXT NOT NULL DEFAULT '', strengths TEXT NOT NULL DEFAULT '', weaknesses TEXT NOT NULL DEFAULT '', relationships TEXT NOT NULL DEFAULT '', arc TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE world_entries(id TEXT PRIMARY KEY, category TEXT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'Draft', updated_at INTEGER NOT NULL);
                 CREATE TABLE timeline_events(id TEXT PRIMARY KEY, title TEXT NOT NULL, story_time TEXT NOT NULL DEFAULT '', story_sort REAL NOT NULL DEFAULT 0, duration TEXT NOT NULL DEFAULT '', characters TEXT NOT NULL DEFAULT '', location TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                 CREATE TABLE terms(id TEXT PRIMARY KEY, zh TEXT NOT NULL, en TEXT NOT NULL, category TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE relations(id TEXT PRIMARY KEY, from_id TEXT NOT NULL, to_id TEXT NOT NULL, kind TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE scene_versions(id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, lang TEXT NOT NULL, body TEXT NOT NULL, note TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL);
                 CREATE TABLE activity(id INTEGER PRIMARY KEY AUTOINCREMENT, text TEXT NOT NULL, at INTEGER NOT NULL);
                 CREATE TABLE scene_deps(id TEXT PRIMARY KEY, from_scene TEXT NOT NULL, to_scene TEXT NOT NULL, kind TEXT NOT NULL DEFAULT '前置', description TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE world_links(id TEXT PRIMARY KEY, from_id TEXT NOT NULL, to_id TEXT NOT NULL, kind TEXT NOT NULL DEFAULT '关联', description TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE annotations(id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, lang TEXT NOT NULL DEFAULT 'zh', start INTEGER NOT NULL, end INTEGER NOT NULL, quote TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                 CREATE TABLE para_state(scene_id TEXT NOT NULL, idx INTEGER NOT NULL, zh_hash TEXT NOT NULL DEFAULT '', en_hash TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL, PRIMARY KEY(scene_id, idx));
                 CREATE TABLE trash(id TEXT PRIMARY KEY, kind TEXT NOT NULL, entity_id TEXT NOT NULL, title TEXT NOT NULL, payload TEXT NOT NULL, deleted_at INTEGER NOT NULL);
                 CREATE TABLE embeddings(doc_key TEXT PRIMARY KEY, kind TEXT NOT NULL, entity_id TEXT NOT NULL, chapter_id TEXT NOT NULL DEFAULT '', title TEXT NOT NULL, content TEXT NOT NULL, content_hash TEXT NOT NULL, model TEXT NOT NULL, dim INTEGER NOT NULL, vector BLOB NOT NULL, updated_at INTEGER NOT NULL);
                 CREATE TABLE ai_history(id TEXT PRIMARY KEY, created_at INTEGER NOT NULL, kind TEXT NOT NULL, model TEXT NOT NULL DEFAULT '', prompt_id TEXT NOT NULL DEFAULT '', prompt_version TEXT NOT NULL DEFAULT '', instruction TEXT NOT NULL DEFAULT '', input_summary TEXT NOT NULL DEFAULT '', original_text TEXT NOT NULL DEFAULT '', output TEXT NOT NULL DEFAULT '', reason TEXT NOT NULL DEFAULT '', adopted INTEGER NOT NULL DEFAULT 0, scene_id TEXT NOT NULL DEFAULT '', lang TEXT NOT NULL DEFAULT 'zh', sel_start INTEGER NOT NULL DEFAULT -1, sel_end INTEGER NOT NULL DEFAULT -1, snapshot_body TEXT NOT NULL DEFAULT '');
                 CREATE TABLE check_feedback(id TEXT PRIMARY KEY, rule_id TEXT NOT NULL, object_key TEXT NOT NULL, kind TEXT NOT NULL, fingerprint TEXT NOT NULL, message TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL DEFAULT 0);
                 CREATE TABLE project_config(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE index_state(id INTEGER PRIMARY KEY CHECK(id=1), model TEXT NOT NULL DEFAULT '', dim INTEGER NOT NULL DEFAULT 0, indexed INTEGER NOT NULL DEFAULT 0, total INTEGER NOT NULL DEFAULT 0, stale INTEGER NOT NULL DEFAULT 0, last_run_at INTEGER NOT NULL DEFAULT 0, last_status TEXT NOT NULL DEFAULT '');
                 INSERT INTO chapters VALUES('ch-71','开端',1,'Draft',1700000000);
                 INSERT INTO scenes VALUES('sc-71','ch-71','雾港',1,'Draft','林晚舟','防波堤','',1700000000);",
            ).unwrap();
        }
        let mut p = Project::open(&dir).unwrap();
        let backup = p.migration_backup.clone().expect("pre-migration backup");
        {
            let conn = Connection::open_with_flags(
                &backup, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            assert!(!column_names(&conn, "scenes").iter().any(|c| c == "synopsis"),
                "backup predates new columns");
        }
        assert_eq!(p.read_scene_body("sc-71", "zh"), body);
        assert_eq!(std::fs::read_to_string(dir.join("Manuscript/Chinese/sc-71.md")).unwrap(), body);
        // New structure features work on the migrated project.
        let folder = p.create_binder_folder("manuscript", "", "第一幕").unwrap();
        p.assign_binder_folder("chapter", "ch-71", "manuscript", &folder.id).unwrap();
        assert_eq!(p.outliner_rows().len(), 2);
        drop(p);
        let p2 = Project::open(&dir).unwrap();
        assert!(p2.migration_backup.is_none(), "idempotent reopen");
        assert_eq!(p2.binder_folders().len(), 1);
        drop(p2);
        let _ = std::fs::remove_dir_all(&root);
    }
}
