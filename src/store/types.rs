//! Domain types shared across the storage layer (moved verbatim from
//! the former monolithic `store.rs`).

use super::util::atomic_write;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// One recycle-bin entry (v0.6.0). Deleted scenes/chapters/characters/
/// world entries are serialized into `payload` (JSON) so they can be
/// restored exactly; permanent deletion removes the row for good.
#[derive(Clone, Debug)]
pub struct TrashItem {
    pub id: String,
    pub kind: String, // scene / chapter / character / world
    pub entity_id: String,
    pub title: String,
    pub deleted_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub id: String,
    pub name: String,
    pub description: String,
    pub language: String,
    pub status: String,
    pub target_words: i64,
    pub created_at: i64,
    pub updated_at: i64,
    /// v0.8.1 R-33: archived projects are hidden from the active
    /// list but fully restorable (never deleted). Old project.json
    /// without the field loads as not archived.
    #[serde(default)]
    pub archived: bool,
}

#[derive(Clone, Debug)]
pub struct ProjectInfo {
    pub dir: PathBuf,
    pub meta: ProjectMeta,
}

#[derive(Clone, Debug)]
pub struct Chapter {
    pub id: String,
    pub title: String,
    pub sort: i64,
    pub status: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub id: String,
    pub chapter_id: String,
    pub title: String,
    pub sort: i64,
    pub status: String,
    pub pov: String,
    pub location: String,
    pub conflict: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Character {
    pub id: String,
    pub name: String,
    pub aliases: String,
    pub age: String,
    pub appearance: String,
    pub personality: String,
    pub background: String,
    pub identity: String,
    pub goal: String,
    pub strengths: String,
    pub weaknesses: String,
    pub relationships: String,
    pub arc: String,
    pub status: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct WorldEntry {
    pub id: String,
    pub category: String,
    pub title: String,
    pub body: String,
    pub tags: String,
    pub status: String, // Draft / Confirmed / Deprecated / Conflicted
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct TimelineEvent {
    pub id: String,
    pub title: String,
    pub story_time: String, // Story Time (in-world), free-form label
    pub story_sort: f64,    // numeric ordering key for story time
    pub duration: String,
    pub characters: String,
    pub location: String,
    pub description: String,
    pub created_at: i64, // Creation Time (real world) — never mixed with story time
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Term {
    pub id: String,
    pub zh: String,       // Chinese term / proper noun
    pub en: String,       // canonical English rendering
    pub category: String, // e.g. 人名 / 地名 / 专名
    pub note: String,
    pub updated_at: i64,
}

/// One bilingual term-consistency problem: the Chinese body of a scene
/// uses `term_zh`, but the English body does not contain `term_en`.
/// Report-only — checking never modifies the manuscript.
#[derive(Clone, Debug, PartialEq)]
pub struct TermIssue {
    pub chapter_title: String,
    pub scene_id: String,
    pub scene_title: String,
    pub term_zh: String,
    pub term_en: String,
}


/// Structured character relation (v0.3.0). Stored in SQLite `relations`;
/// the free-text `relationships` field on Character remains as notes.
#[derive(Clone, Debug, Default)]
pub struct Relation {
    pub id: String,
    pub from_id: String,
    pub to_id: String,
    pub kind: String,        // e.g. 亦师亦友 / 父女 / 对手
    pub description: String,
    pub updated_at: i64,
}

/// One local snapshot of a scene body (v0.3.0 version history).
#[derive(Clone, Debug)]
pub struct SceneVersion {
    pub id: String,
    pub scene_id: String,
    pub lang: String,
    pub body: String,
    pub note: String,
    pub created_at: i64,
}

/// One timeline problem found by the report-only conflict check.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineIssue {
    pub kind: String,
    pub message: String,
    pub event_ids: Vec<String>,
}

/// An entity referenced by a scene body: explicit `@人物` / `#设定`
/// mentions plus automatic name/title occurrence counting.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityRef {
    pub kind: String, // character / world
    pub id: String,
    pub name: String,
    pub count: usize,         // total occurrences in zh body
    pub explicit: usize,      // @name / #title mentions
}

/// One lexical-retrieval hit with citation source (v0.3.0).
/// This is keyword/BM25-style retrieval, NOT vector RAG.
#[derive(Clone, Debug)]
pub struct Citation {
    pub kind: String, // scene / character / world / timeline / term
    pub id: String,
    pub chapter_id: String,
    pub title: String,
    pub snippet: String,
    pub score: f64,
}

/// One report-only problem from the v0.4.0 check centre (character
/// consistency / world conflicts / translation quality). Checking never
/// modifies the manuscript; `scene_id`/`target_*` allow click-to-jump.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckIssue {
    /// Rule family (v0.7.0): term / translation / character / world /
    /// timeline / dep. Empty for legacy constructions — the stable
    /// issue key then derives the family from `kind`.
    pub rule: String,
    pub kind: String,
    pub message: String,
    pub chapter_id: String,
    pub scene_id: String,
    pub target_kind: String, // character / world / scene / ""
    pub target_id: String,
}

impl Default for CheckIssue {
    fn default() -> Self {
        Self {
            rule: String::new(),
            kind: String::new(),
            message: String::new(),
            chapter_id: String::new(),
            scene_id: String::new(),
            target_kind: String::new(),
            target_id: String::new(),
        }
    }
}

/// Retrieval scope for the AI context selector (v0.4.0). When
/// `whole_project` is false, only the explicitly selected scene /
/// character / world entry documents are searched.
#[derive(Clone, Debug, Default)]
pub struct SearchScope {
    pub whole_project: bool,
    pub scene_id: Option<String>,
    pub character_id: Option<String>,
    pub world_id: Option<String>,
    /// v0.9.2 R-04: include Research items in RAG context.
    pub include_research: bool,
}
impl SearchScope {
    pub fn whole() -> Self { Self { whole_project: true, ..Default::default() } }
    pub fn is_empty(&self) -> bool {
        !self.whole_project && self.scene_id.is_none()
            && self.character_id.is_none() && self.world_id.is_none()
    }
    pub fn allows(&self, kind: &str, id: &str) -> bool {
        if kind == "research" { return self.whole_project || self.include_research; }
        if self.whole_project { return true; }
        match kind {
            "scene" => self.scene_id.as_deref() == Some(id),
            "character" => self.character_id.as_deref() == Some(id),
            "world" => self.world_id.as_deref() == Some(id),
            _ => false,
        }
    }
    pub fn describe(&self) -> String {
        if self.whole_project { return "整个项目".into(); }
        let mut parts = Vec::new();
        if self.scene_id.is_some() { parts.push("当前场景"); }
        if self.character_id.is_some() { parts.push("指定人物"); }
        if self.world_id.is_some() { parts.push("指定设定"); }
        if self.include_research { parts.push("Research 研究资料"); }
        if parts.is_empty() { "未选择上下文".into() } else { parts.join(" + ") }
    }
}

/// Detailed project statistics (v0.4.0), all derived from local storage.
#[derive(Clone, Debug, Default)]
pub struct DetailedStats {
    pub zh_words: usize,
    pub en_words: usize,
    /// (chapter title, words zh+en, scene count)
    pub chapter_words: Vec<(String, usize, usize)>,
    /// (character name, scenes appeared in, total mentions)
    pub character_appearances: Vec<(String, usize, usize)>,
    /// (scene status, count)
    pub scene_status: Vec<(String, usize)>,
    /// (date YYYY-MM-DD, approx new words that day) derived from scene
    /// version snapshots: positive word-count deltas between consecutive
    /// snapshots. Approximate by construction; empty without snapshots.
    pub daily_words: Vec<(String, usize)>,
    /// (date, activity log entries that day)
    pub daily_activity: Vec<(String, usize)>,
}

/// Persisted workspace layout (v0.3.0): theme, panel visibility/widths,
/// workspace preset. Stored as JSON in the data root, not per project.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LayoutConfig {
    #[serde(default = "default_theme")]
    pub theme: String, // auto / dark / light
    #[serde(default = "default_true")]
    pub show_explorer: bool,
    #[serde(default = "default_true")]
    pub show_inspector: bool,
    #[serde(default = "default_explorer_w")]
    pub explorer_w: f32,
    #[serde(default = "default_inspector_w")]
    pub inspector_w: f32,
    #[serde(default)]
    pub preset: String, // writing / planning / research / ""
    /// Pinned tab keys (v0.4.0), restored on startup. Old layout.json
    /// without these fields still loads via serde defaults.
    #[serde(default)]
    pub pinned_tabs: Vec<String>,
    /// Recently visited tab keys, most recent first (v0.4.0).
    #[serde(default)]
    pub recent_tabs: Vec<String>,
    /// Tab order keys after drag-reorder (v0.5.0).
    #[serde(default)]
    pub tab_order: Vec<String>,
    /// Custom keybindings: command -> "ctrl+k" style string (v0.5.0).
    #[serde(default)]
    pub keybindings: HashMap<String, String>,
    /// Ollama address (host:port) and embedding model (v0.5.0).
    #[serde(default)]
    pub ollama_addr: String,
    #[serde(default)]
    pub embed_model: String,
    /// Selected writing model (v0.7.0); empty = first available.
    #[serde(default)]
    pub chat_model: String,
    /// Stream AI output token-by-token when true (v0.7.0).
    #[serde(default = "default_true")]
    pub ai_stream: bool,
    /// Whole-generation timeout, seconds (v0.7.0).
    #[serde(default = "default_ai_timeout")]
    pub ai_timeout_secs: u64,
    /// Per-chunk embedding timeout, seconds (v0.7.0).
    #[serde(default = "default_embed_timeout")]
    pub embed_timeout_secs: u64,
    /// Context-window limit for the budget estimate display (v0.7.0).
    #[serde(default = "default_context_limit")]
    pub ai_context_limit: usize,
    /// Restic repository path + password file path (never the password
    /// itself) (v0.5.0).
    /// Explorer shows the unified Binder instead of module lists
    /// (v0.8.0 R-01).
    #[serde(default)]
    pub explorer_binder: bool,
    /// v0.8.1 R-13 split editor: ratio 0.2..0.8, orientation
    /// "lr"/"tb", reference side locked read-only, follow current scene.
    #[serde(default = "default_split_ratio")]
    pub split_ratio: f32,
    #[serde(default)]
    pub split_vertical: bool,
    #[serde(default)]
    pub split_locked: bool,
    #[serde(default)]
    pub split_follow: bool,
    /// v0.8.1 R-12 focus/typewriter settings.
    #[serde(default)]
    pub focus_typewriter: String, // off / center / third
    #[serde(default)]
    pub focus_line_highlight: bool,
    #[serde(default = "default_paper_w")]
    pub focus_paper_w: f32,
    #[serde(default = "default_focus_font")]
    pub focus_font_size: f32,
    #[serde(default = "default_focus_line_h")]
    pub focus_line_height: f32,
    #[serde(default)]
    pub focus_theme: String, // warm / dark / green / system
    #[serde(default)]
    pub session_word_goal: i64,
    /// v0.8.1 R-33 backup reminder threshold in days (0 = off).
    #[serde(default = "default_backup_reminder_days")]
    pub backup_reminder_days: i64,
    #[serde(default)]
    pub restic_repo: String,
    #[serde(default)]
    pub restic_password_file: String,
    /// v1.0 R-37 accessibility/i18n settings.
    #[serde(default)]
    pub a11y: crate::a11y::A11ySettings,
    /// v1.1.0 Nocturne Desk preferences (layout only, never project DB).
    #[serde(default)]
    pub nocturne: crate::nocturne::NocturneConfig,
    /// v1.2.0 manual graph node positions: graph key
    /// (characters/world/plot) -> node id -> [x, y] world coords.
    /// Layout only; the project DB/data layer is untouched.
    #[serde(default)]
    pub graph_positions: HashMap<String, HashMap<String, [f32; 2]>>,
    /// v1.3.0 stage-4 presentation convergence: per-section fold
    /// overrides (key -> expanded), see `crate::presentation`.
    /// Layout only; absent key = registry default (folded).
    #[serde(default)]
    pub section_expanded: HashMap<String, bool>,
    /// v2.0.0 appearance id (day-study/night-study/high-contrast);
    /// empty = migrate from legacy theme/nocturne fields.
    #[serde(default)]
    pub appearance: String,
    /// v2.0.0 density id (comfort/standard/compact).
    #[serde(default)]
    pub density: String,
    /// v2.0.0 view-position memory (selection/scroll/expanded).
    #[serde(default)]
    pub view_memory: crate::v2::ViewMemory,
    /// v2.0.0 progressive hints the user dismissed.
    #[serde(default)]
    pub dismissed_hints: Vec<String>,
    /// v2.0.0 milestone flags for progressive hints.
    #[serde(default)]
    pub exported_once: bool,
    #[serde(default)]
    pub restructured_once: bool,
    /// v2.1.0 automatic update reminder: check on startup in
    /// background (default on, user can switch off). Only a
    /// version GET; failure/private-repo 404 stays silent.
    #[serde(default = "default_true")]
    pub update_auto_check: bool,
    /// v2.1.0 update source URL; empty = GitHub Releases API
    /// default (see crate::update). No credentials accepted.
    #[serde(default)]
    pub update_url: String,
    /// v2.1.0 version the user chose to skip ("不再提醒此版").
    #[serde(default)]
    pub update_dismissed_version: String,
    /// v3.0.0 texture strength id (clean/standard/rich);
    /// empty/absent = standard. Optional field only: old
    /// configs migrate keeping paper/lamp/sound/font/density.
    #[serde(default)]
    pub texture: String,
    /// v3.1.0 editor assists: auto-pair brackets/quotes and
    /// smart punctuation. Optional fields; absent = on (the
    /// recommended default), zero schema change.
    #[serde(default = "default_true")]
    pub auto_pair: bool,
    #[serde(default = "default_true")]
    pub smart_punct: bool,
    /// v4.2.0 MCP local connection: default OFF; level read /
    /// propose (empty = read). Optional fields, zero schema change.
    #[serde(default)]
    pub mcp_enabled: bool,
    #[serde(default)]
    pub mcp_level: String,
}
fn default_theme() -> String { "auto".into() }
fn default_true() -> bool { true }
fn default_ai_timeout() -> u64 { 300 }
fn default_embed_timeout() -> u64 { 120 }
fn default_context_limit() -> usize { 8192 }
fn default_split_ratio() -> f32 { 0.5 }
fn default_paper_w() -> f32 { 760.0 }
fn default_focus_font() -> f32 { 17.0 }
fn default_focus_line_h() -> f32 { 1.8 }
fn default_backup_reminder_days() -> i64 { 7 }
fn default_explorer_w() -> f32 { 232.0 }
fn default_inspector_w() -> f32 { 272.0 }
impl Default for LayoutConfig {
    fn default() -> Self {
        Self { theme: default_theme(), show_explorer: true, show_inspector: true,
               explorer_w: 232.0, inspector_w: 272.0, preset: String::new(),
               pinned_tabs: Vec::new(), recent_tabs: Vec::new(),
               tab_order: Vec::new(), keybindings: HashMap::new(),
               ollama_addr: String::new(), embed_model: String::new(),
               chat_model: String::new(), ai_stream: true,
               ai_timeout_secs: default_ai_timeout(),
               embed_timeout_secs: default_embed_timeout(),
               ai_context_limit: default_context_limit(),
               explorer_binder: false,
               split_ratio: 0.5, split_vertical: false, split_locked: false,
               split_follow: false, focus_typewriter: "center".into(),
               focus_line_highlight: true, focus_paper_w: 760.0,
               focus_font_size: 17.0, focus_line_height: 1.8,
               focus_theme: "warm".into(), session_word_goal: 1000,
               backup_reminder_days: 7,
               restic_repo: String::new(), restic_password_file: String::new(),
               a11y: crate::a11y::A11ySettings::default(),
               nocturne: crate::nocturne::NocturneConfig::default(),
               graph_positions: HashMap::new(), section_expanded: HashMap::new(),
               appearance: String::new(), density: String::new(),
               view_memory: crate::v2::ViewMemory::default(),
               dismissed_hints: Vec::new(), exported_once: false,
               restructured_once: false, update_auto_check: true,
               update_url: String::new(),
               update_dismissed_version: String::new(),
               texture: String::new(),
               auto_pair: true, smart_punct: true,
               mcp_enabled: false, mcp_level: String::new() }
    }
}
impl LayoutConfig {
    pub fn load(root: &Path) -> Self {
        std::fs::read_to_string(root.join("layout.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        std::fs::create_dir_all(root)?;
        atomic_write(&root.join("layout.json"), serde_json::to_string_pretty(self)?.as_bytes())?;
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub kind: String, // scene / character / world
    pub id: String,
    pub chapter_id: String,
    pub title: String,
    pub snippet: String,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectStats {
    pub total_words: usize,
    pub chapter_count: usize,
    pub scene_count: usize,
    pub character_count: usize,
    pub world_count: usize,
    pub last_edited: i64,
}

#[derive(Clone, Debug, Default)]
pub struct SceneDep {
    pub id: String,
    pub from_scene: String, // prerequisite scene
    pub to_scene: String,   // dependent scene
    pub kind: String,
    pub description: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct WorldLink {
    pub id: String,
    pub from_id: String,
    pub to_id: String,
    pub kind: String,
    pub description: String,
    pub updated_at: i64,
    pub derived: bool, // true when inferred from #mentions, not stored
}

#[derive(Clone, Debug, Default)]
pub struct Annotation {
    pub id: String,
    pub scene_id: String,
    pub lang: String,
    pub start: i64, // byte offset in body
    pub end: i64,
    pub quote: String,
    pub note: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub stale: bool, // quote no longer matches body[start..end]
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParaPair {
    pub idx: usize,
    pub zh: String,
    pub en: String,
    /// translated / untranslated / stale / extra-en / empty
    pub status: String,
}

/// One saved AI generation (v0.7.0, SQLite `ai_history`). Every
/// generation is recorded automatically; `adopted` tracks the Diff
/// Review outcome: 0 = pending / reference-only, 1 = adopted,
/// -1 = rejected, 2 = adopted then rolled back. `snapshot_body` is
/// the full scene body before adoption, enabling rollback;
/// `original_text` + selection offsets enable reopening the Diff.
#[derive(Clone, Debug, Default)]
pub struct AiHistoryEntry {
    pub id: String,
    pub created_at: i64,
    /// revision / selection / summary / qa / translate / deep-check
    pub kind: String,
    pub model: String,
    pub prompt_id: String,
    pub prompt_version: String,
    pub instruction: String,
    pub input_summary: String,
    pub original_text: String,
    pub output: String,
    pub reason: String,
    pub adopted: i64,
    pub scene_id: String,
    pub lang: String,
    pub sel_start: i64, // byte offset, -1 = whole scene / n/a
    pub sel_end: i64,
    pub snapshot_body: String, // pre-adoption body, empty until adopted
}

impl AiHistoryEntry {
    pub fn kind_label(&self) -> &'static str {
        match self.kind.as_str() {
            "revision" => "整场景修改",
            "selection" => "选区改写",
            "summary" => "场景摘要",
            "qa" => "设定查询",
            "translate" => "逐段翻译",
            "deep-check" => "人物深检",
            "scene-polish" => "场景内润色",
            "scene-expand" => "场景内扩写",
            "scene-consistency" => "场景内查一致性",
            "scene-continue" => "段落旁续写",
            _ => "AI 生成",
        }
    }
    pub fn adopted_label(&self) -> &'static str {
        match self.adopted {
            1 => "已采纳",
            -1 => "已拒绝",
            2 => "已回退",
            _ => "待确认/仅供参考",
        }
    }
}

/// Persisted vector-index state (v0.7.0, SQLite `index_state`, one row):
/// what the last build did, so the panel can show it across restarts.
#[derive(Clone, Debug, Default)]
pub struct IndexStateInfo {
    pub model: String,
    pub dim: i64,
    pub indexed: i64,
    pub total: i64,
    pub stale: i64,
    pub last_run_at: i64,
    pub last_status: String,
}

/// Live index detail derived from the embeddings table + documents.
#[derive(Clone, Debug, Default)]
pub struct EmbeddingDetail {
    pub indexed: usize,
    pub total: usize,
    pub stale: usize,
    pub dim: i64,
    pub last_updated_at: i64, // max(updated_at) for the model, 0 = none
}

#[derive(Clone, Debug)]
pub struct EmbedDoc {
    pub doc_key: String,
    pub kind: String,
    pub entity_id: String,
    pub chapter_id: String,
    pub title: String,
    pub content: String,
    pub content_hash: String,
}
