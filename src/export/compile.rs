//! Compile system (v0.9.0 upper, R-19): versioned, savable compile
//! presets (project-level + global-level JSON), placeholder fields,
//! style inheritance (project style set -> template -> this-run
//! override), preflight checks, cancellation/progress tokens for
//! long exports, batch multi-format compile specs and the
//! `Exports/manifest.json` export manifest.
//!
//! Presets are plain JSON files so they survive restarts and can be
//! copied between projects/machines. Schema is versioned
//! (`schema_version`); older files are migrated, newer-than-supported
//! or invalid files are rejected with an actionable error instead of
//! being silently half-applied.

use super::model::{ExportOptions, ExportTemplate};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const COMPILE_SCHEMA_VERSION: u32 = 1;
pub const COMPILE_FORMATS: [&str; 9] =
    ["pdf", "docx", "odt", "epub", "rtf", "html", "fountain", "md", "txt"];

/// Cancellation token + chunked progress for long compiles (R-20:
/// 500k-char export must be cancellable and not freeze the UI; the
/// pipeline checks the token between chapters/formats and reports
/// progress per chunk — logic-layer evidence in tests).
#[derive(Clone, Default)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
}
impl CancelToken {
    pub fn new() -> Self { Self::default() }
    pub fn cancel(&self) { self.flag.store(true, Ordering::SeqCst); }
    pub fn is_cancelled(&self) -> bool { self.flag.load(Ordering::SeqCst) }
    pub fn check(&self) -> Result<()> {
        anyhow::ensure!(!self.is_cancelled(), "编译已取消（未写入任何文件，原项目不变）");
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CompileProgress {
    pub done: usize,
    pub total: usize,
    pub current: String,
}
impl CompileProgress {
    pub fn fraction(&self) -> f32 {
        if self.total == 0 { 1.0 } else { self.done as f32 / self.total as f32 }
    }
}

/// One savable compile preset (R-19). All fields have serde defaults
/// so a v0/hand-written partial file still loads (then migrates).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CompilePreset {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub name: String,
    /// project / global (where it was loaded from; not authoritative)
    #[serde(default)]
    pub scope: String,
    #[serde(default = "def_template")]
    pub template: String, // submission / print / minimal
    #[serde(default)]
    pub formats: Vec<String>,
    /// all / collection / selected
    #[serde(default = "def_all")]
    pub include_scope: String,
    #[serde(default)]
    pub collection_id: String,
    #[serde(default)]
    pub selected_scene_ids: Vec<String>,
    #[serde(default = "def_true")]
    pub collection_order: bool,
    // filters
    #[serde(default)]
    pub filter_statuses: Vec<String>,
    #[serde(default)]
    pub filter_labels: Vec<String>,
    /// respect compile_include=0 (default) or include excluded scenes
    #[serde(default = "def_true")]
    pub respect_compile_include: bool,
    // layout
    #[serde(default = "def_true")]
    pub cover: bool,
    #[serde(default = "def_true")]
    pub toc: bool,
    #[serde(default = "def_true")]
    pub header_footer: bool,
    #[serde(default = "def_true")]
    pub chapter_page_break: bool,
    #[serde(default)]
    pub scene_page_break: bool,
    #[serde(default)]
    pub show_scene_titles: bool,
    #[serde(default)]
    pub scene_separator: String,
    #[serde(default = "def_classic")]
    pub cover_template: String,
    #[serde(default = "def_one")]
    pub toc_depth: u8,
    #[serde(default)]
    pub odd_even_header: bool,
    #[serde(default = "def_header")]
    pub header_template: String,
    #[serde(default = "def_footer")]
    pub footer_template: String,
    #[serde(default = "def_chapter_tpl")]
    pub chapter_title_template: String,
    #[serde(default = "def_center")]
    pub title_style: String,
    // type
    #[serde(default)]
    pub font_family: String,
    #[serde(default)]
    pub latin_font_family: String,
    #[serde(default)]
    pub body_pt: f32,
    #[serde(default)]
    pub heading_pt: f32,
    #[serde(default)]
    pub line_spacing: f32,
    // images / notes / bilingual
    #[serde(default = "def_embed")]
    pub image_mode: String, // embed / scale / omit / compress (v2 re-encode)
    #[serde(default = "def_scale")]
    pub image_scale: f32,
    #[serde(default = "def_footnote")]
    pub footnote_mode: String, // footnote / endnote / none
    #[serde(default)]
    pub include_annotations: bool,
    /// zh / en / parallel / separate (separate = one file per language)
    #[serde(default = "def_zh")]
    pub bilingual: String,
    #[serde(default)]
    pub html_split: bool,
    // metadata
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub anonymous: bool,
    #[serde(default = "def_lang")]
    pub language: String,
    #[serde(default)]
    pub keywords: String,
    #[serde(default)]
    pub copyright: String,
    #[serde(default)]
    pub version_label: String,
    /// Take a safety snapshot (backup zip) before compiling.
    #[serde(default = "def_true")]
    pub safety_snapshot: bool,
    /// v0.9.1 R-14: final / show / accept
    #[serde(default = "def_final")]
    pub revision_mode: String,
    /// v0.9.1 R-30: all / exclude / only
    #[serde(default = "def_all")]
    pub ai_content_mode: String,
}
fn def_final() -> String { "final".into() }
fn def_template() -> String { "submission".into() }
fn def_all() -> String { "all".into() }
fn def_true() -> bool { true }
fn def_classic() -> String { "classic".into() }
fn def_one() -> u8 { 1 }
fn def_header() -> String { "{project_title}".into() }
fn def_footer() -> String { "{page}".into() }
fn def_chapter_tpl() -> String { "第{chapter_number}章 {chapter_title}".into() }
fn def_center() -> String { "center".into() }
fn def_embed() -> String { "embed".into() }
fn def_scale() -> f32 { 1.0 }
fn def_footnote() -> String { "footnote".into() }
fn def_zh() -> String { "zh".into() }
fn def_lang() -> String { "zh-CN".into() }

impl Default for CompilePreset {
    fn default() -> Self {
        serde_json::from_value(serde_json::json!({
            "schema_version": COMPILE_SCHEMA_VERSION,
            "name": "投稿版（默认）",
            "formats": ["pdf"],
        })).expect("default preset")
    }
}

impl CompilePreset {
    pub fn builtin(name: &str) -> Self {
        let mut p = Self::default();
        match name {
            "print" => { p.name = "打印版".into(); p.template = "print".into(); }
            "ebook" => {
                p.name = "电子书版".into(); p.template = "print".into();
                p.formats = vec!["epub".into()]; p.toc_depth = 2;
                p.show_scene_titles = true;
            }
            "minimal" => {
                p.name = "简洁版".into(); p.template = "minimal".into();
                p.cover = false; p.toc = false; p.header_footer = false;
                p.chapter_page_break = false;
            }
            _ => {}
        }
        p
    }

    /// Validate + migrate. Returns the (possibly migrated) preset.
    pub fn validate(mut self) -> Result<Self> {
        anyhow::ensure!(
            self.schema_version <= COMPILE_SCHEMA_VERSION,
            "编译预设 schema_version={} 高于本版支持的 {}，请升级 Novel Studio 后再用（预设文件未被修改）",
            self.schema_version, COMPILE_SCHEMA_VERSION
        );
        // v0 -> v1 migration: fill fields introduced in v1.
        if self.schema_version == 0 {
            self.schema_version = COMPILE_SCHEMA_VERSION;
            if self.formats.is_empty() { self.formats = vec!["pdf".into()]; }
            if self.include_scope.is_empty() { self.include_scope = "all".into(); }
            if self.bilingual.is_empty() { self.bilingual = "zh".into(); }
            if self.footnote_mode.is_empty() { self.footnote_mode = "footnote".into(); }
            if self.image_mode.is_empty() { self.image_mode = "embed".into(); }
            if self.image_scale == 0.0 { self.image_scale = 1.0; }
            if self.toc_depth == 0 { self.toc_depth = 1; }
        }
        anyhow::ensure!(!self.name.trim().is_empty(), "编译预设名称不能为空");
        anyhow::ensure!(
            matches!(self.template.as_str(), "submission" | "print" | "minimal"),
            "未知模板 {}（submission/print/minimal）", self.template);
        anyhow::ensure!(
            matches!(self.include_scope.as_str(), "all" | "collection" | "selected"),
            "未知包含范围 {}（all/collection/selected）", self.include_scope);
        if self.include_scope == "collection" {
            anyhow::ensure!(!self.collection_id.is_empty(),
                "包含范围为集合时必须选择集合（collection_id 为空）");
        }
        anyhow::ensure!(
            matches!(self.bilingual.as_str(), "zh" | "en" | "parallel" | "separate"),
            "未知双语模式 {}（zh/en/parallel/separate）", self.bilingual);
        anyhow::ensure!(
            matches!(self.footnote_mode.as_str(), "footnote" | "endnote" | "none"),
            "未知脚注模式 {}", self.footnote_mode);
        anyhow::ensure!(
            matches!(self.revision_mode.as_str(), "final" | "show" | "accept"),
            "未知修订导出模式 {}（final/show/accept）", self.revision_mode);
        anyhow::ensure!(
            matches!(self.ai_content_mode.as_str(), "all" | "exclude" | "only"),
            "未知 AI 内容模式 {}（all/exclude/only）", self.ai_content_mode);
        anyhow::ensure!(
            matches!(self.image_mode.as_str(), "embed" | "scale" | "omit" | "compress"),
            "未知图片处理 {}", self.image_mode);
        anyhow::ensure!((1..=3).contains(&self.toc_depth), "目录深度须为 1–3");
        for f in &self.formats {
            anyhow::ensure!(COMPILE_FORMATS.contains(&f.as_str()),
                "未知输出格式 {f}（支持 {}）", COMPILE_FORMATS.join("/"));
        }
        if self.body_pt != 0.0 {
            anyhow::ensure!((6.0..=36.0).contains(&self.body_pt), "正文字号须为 6–36pt");
        }
        if self.line_spacing != 0.0 {
            anyhow::ensure!((1.0..=3.0).contains(&self.line_spacing), "行距须为 1.0–3.0");
        }
        Ok(self)
    }

    pub fn from_json(text: &str) -> Result<Self> {
        let p: Self = serde_json::from_str(text).context("编译预设 JSON 解析失败")?;
        p.validate()
    }
    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Style inheritance (R-19): project style set (base options,
    /// e.g. author/language from project settings) -> template
    /// defaults -> this preset's explicit overrides. The export
    /// panel previews the resolved result before compiling.
    pub fn resolve_options(&self, project_base: &ExportOptions) -> ExportOptions {
        let mut o = ExportTemplate::from_id(&self.template).default_options();
        // project style set layer
        if o.author.is_empty() { o.author = project_base.author.clone(); }
        if !project_base.language.is_empty() { o.language = project_base.language.clone(); }
        if o.keywords.is_empty() { o.keywords = project_base.keywords.clone(); }
        if o.copyright.is_empty() { o.copyright = project_base.copyright.clone(); }
        // preset layer (explicit wins)
        o.cover = self.cover; o.toc = self.toc;
        o.header_footer = self.header_footer;
        o.chapter_page_break = self.chapter_page_break;
        o.scene_page_break = self.scene_page_break;
        o.show_scene_titles = self.show_scene_titles;
        o.scene_separator = self.scene_separator.clone();
        o.cover_template = self.cover_template.clone();
        o.toc_depth = self.toc_depth;
        o.odd_even_header = self.odd_even_header;
        o.header_template = self.header_template.clone();
        o.footer_template = self.footer_template.clone();
        o.chapter_title_template = self.chapter_title_template.clone();
        o.title_style = self.title_style.clone();
        if !self.font_family.is_empty() { o.font_family = self.font_family.clone(); }
        if !self.latin_font_family.is_empty() {
            o.latin_font_family = self.latin_font_family.clone();
        }
        o.body_pt = self.body_pt; o.heading_pt = self.heading_pt;
        o.line_spacing = self.line_spacing;
        o.image_mode = self.image_mode.clone();
        o.image_scale = if self.image_scale > 0.0 { self.image_scale } else { 1.0 };
        o.footnote_mode = self.footnote_mode.clone();
        o.include_annotations = self.include_annotations;
        if !self.author.is_empty() { o.author = self.author.clone(); }
        o.anonymous = self.anonymous;
        if !self.language.is_empty() { o.language = self.language.clone(); }
        if !self.keywords.is_empty() { o.keywords = self.keywords.clone(); }
        if !self.copyright.is_empty() { o.copyright = self.copyright.clone(); }
        o.version_label = self.version_label.clone();
        o.revision_mode = self.revision_mode.clone();
        o.ai_content_mode = self.ai_content_mode.clone();
        o
    }

    /// Human-readable resolved-style summary for the live (structure)
    /// preview — labelled a simplification in the UI/docs: it shows
    /// effective values, not a pixel-faithful page rendering.
    pub fn preview_summary(&self, project_base: &ExportOptions) -> String {
        let o = self.resolve_options(project_base);
        let m = o.metrics();
        format!(
            "预设「{}」· 模板 {} · 正文 {:.1}pt/{:.2} 倍行距 · 标题 {:.0}pt · 字体 {}/{} · \
             封面{} 目录{}(深度{}) 页眉页脚{}{} 章前分页{} 场景标题{} · 双语 {} · 脚注 {} · 图片 {} · 范围 {}{}{}",
            self.name, o.template.label(), m.body_pt, m.line_spacing, m.heading_pt,
            o.font_family, o.latin_font_family,
            if o.cover { "✓" } else { "—" }, if o.toc { "✓" } else { "—" }, o.toc_depth,
            if o.header_footer { "✓" } else { "—" },
            if o.odd_even_header { "（奇偶页）" } else { "" },
            if o.chapter_page_break { "✓" } else { "—" },
            if o.show_scene_titles { "✓" } else { "—" },
            self.bilingual, o.footnote_mode, o.image_mode, self.include_scope,
            if self.filter_statuses.is_empty() { String::new() }
                else { format!(" · 状态过滤 {}", self.filter_statuses.join("/")) },
            if self.filter_labels.is_empty() { String::new() }
                else { format!(" · 标签过滤 {}", self.filter_labels.join("/")) },
        )
    }
}

/// Placeholder field values (R-19).
#[derive(Clone, Debug, Default)]
pub struct PlaceholderCtx {
    pub project_title: String,
    pub author: String,
    pub chapter_title: String,
    pub chapter_number: usize,
    pub scene_title: String,
    pub word_count: usize,
    pub date: String,
    pub volume: String,
    pub part: String,
    pub page: usize,
    pub version: String,
}

/// Expand `{project_title}` `{author}` `{chapter_title}`
/// `{chapter_number}` `{scene_title}` `{word_count}` `{date}`
/// `{volume}` `{part}` `{page}` `{version}`. Unknown placeholders
/// are left as-is (visible, not silently dropped).
pub fn expand_placeholders(template: &str, ctx: &PlaceholderCtx) -> String {
    template
        .replace("{project_title}", &ctx.project_title)
        .replace("{author}", &ctx.author)
        .replace("{chapter_title}", &ctx.chapter_title)
        .replace("{chapter_number}", &ctx.chapter_number.to_string())
        .replace("{scene_title}", &ctx.scene_title)
        .replace("{word_count}", &ctx.word_count.to_string())
        .replace("{date}", &ctx.date)
        .replace("{volume}", &ctx.volume)
        .replace("{part}", &ctx.part)
        .replace("{page}", &ctx.page.to_string())
        .replace("{version}", &ctx.version)
}

/// YYYY-MM-DD from unix seconds (UTC; date placeholder only).
pub fn date_string(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    // civil-from-days (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

// ------------------------------------------------------- preset storage

pub fn project_presets_dir(project_dir: &Path) -> PathBuf {
    project_dir.join("CompilePresets")
}
pub fn global_presets_dir(data_root: &Path) -> PathBuf {
    data_root.join("CompilePresets")
}

fn preset_file_name(name: &str) -> String {
    format!("{}.json", crate::store::util::slugify(name))
}

/// Save a preset JSON into `dir` (atomic write). Caller is
/// responsible for the read-only guard on project-level saves.
pub fn save_preset_to(dir: &Path, preset: &CompilePreset) -> Result<PathBuf> {
    let preset = preset.clone().validate()?;
    std::fs::create_dir_all(dir)?;
    let path = dir.join(preset_file_name(&preset.name));
    crate::store::util::atomic_write(&path, preset.to_json()?.as_bytes())?;
    Ok(path)
}

/// List presets in a directory; unreadable/invalid files are
/// reported in the second return value, never silently dropped.
pub fn list_presets_in(dir: &Path, scope: &str) -> (Vec<CompilePreset>, Vec<String>) {
    let mut out = Vec::new();
    let mut errors = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return (out, errors) };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "json").unwrap_or(false)).collect();
    files.sort();
    for f in files {
        match std::fs::read_to_string(&f).map_err(anyhow::Error::from)
            .and_then(|t| CompilePreset::from_json(&t))
        {
            Ok(mut p) => { p.scope = scope.to_string(); out.push(p); }
            Err(e) => errors.push(format!("{}: {e}", f.display())),
        }
    }
    (out, errors)
}

pub fn delete_preset_in(dir: &Path, name: &str) -> Result<()> {
    let path = dir.join(preset_file_name(name));
    anyhow::ensure!(path.is_file(), "预设「{name}」不存在");
    std::fs::remove_file(&path)?;
    Ok(())
}

// ------------------------------------------------------------- preflight

#[derive(Clone, Debug, PartialEq)]
pub struct PreflightIssue {
    /// empty-scene / untranslated / missing-image / broken-link /
    /// unsaved / missing-glyph / low-res-image / font-missing / overflow
    pub kind: String,
    pub message: String,
    pub chapter_title: String,
    pub scene_title: String,
    /// true = blocks compile only if caller chooses; warnings never
    /// silently drop content.
    pub blocking: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PreflightReport {
    pub issues: Vec<PreflightIssue>,
    pub chapter_count: usize,
    pub scene_count: usize,
    pub word_count: usize,
}
impl PreflightReport {
    pub fn summary(&self) -> String {
        if self.issues.is_empty() {
            format!("编译前检查通过：{} 章 / {} 场景 / {} 字，无问题",
                self.chapter_count, self.scene_count, self.word_count)
        } else {
            let kinds: Vec<String> = self.issues.iter().take(6)
                .map(|i| i.message.clone()).collect();
            format!("编译前检查：{} 章 / {} 场景 / {} 字，{} 个提示：{}{}",
                self.chapter_count, self.scene_count, self.word_count,
                self.issues.len(), kinds.join("；"),
                if self.issues.len() > 6 { "；…" } else { "" })
        }
    }
}

// -------------------------------------------------------------- manifest

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ManifestEntry {
    pub file: String,
    pub format: String,
    pub preset_name: String,
    pub template: String,
    pub template_version: u32,
    pub scene_order: Vec<String>,
    pub chapter_titles: Vec<String>,
    pub word_count: usize,
    pub exported_at: i64,
    pub exported_date: String,
    pub file_bytes: u64,
    /// Font embedding note incl. OFL licence (R-20).
    pub font_embedding: String,
    pub warnings: Vec<String>,
    pub validation: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ExportManifest {
    pub schema_version: u32,
    pub project_title: String,
    pub entries: Vec<ManifestEntry>,
}

/// Append/replace entries in `Exports/manifest.json` (atomic).
/// Existing manifest with a newer schema is preserved untouched and
/// reported as an error rather than clobbered.
pub fn record_manifest(exports_dir: &Path, title: &str,
                       new_entries: Vec<ManifestEntry>) -> Result<PathBuf> {
    std::fs::create_dir_all(exports_dir)?;
    let path = exports_dir.join("manifest.json");
    let mut manifest: ExportManifest = if path.is_file() {
        let text = std::fs::read_to_string(&path)?;
        let m: ExportManifest = serde_json::from_str(&text)
            .context("Exports/manifest.json 解析失败，未覆盖原清单")?;
        anyhow::ensure!(m.schema_version <= COMPILE_SCHEMA_VERSION,
            "Exports/manifest.json schema 高于本版，未覆盖");
        m
    } else {
        ExportManifest { schema_version: COMPILE_SCHEMA_VERSION,
                         project_title: title.to_string(), entries: Vec::new() }
    };
    manifest.project_title = title.to_string();
    for e in new_entries {
        manifest.entries.retain(|x| x.file != e.file);
        manifest.entries.push(e);
    }
    crate::store::util::atomic_write(
        &path, serde_json::to_string_pretty(&manifest)?.as_bytes())?;
    Ok(path)
}

pub const FONT_OFL_NOTE: &str =
    "嵌入字体为系统已安装 CJK 字体（如 Noto CJK / Source Han，SIL OFL-1.1）的子集，\
     仅含本书用到的字形，保留原字体版权信息；字体文件不随 Novel Studio 分发";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_validate_migrate_and_reject() {
        // v0 partial file migrates
        let p = CompilePreset::from_json(
            r#"{"name":"某出版社 A5 投稿","template":"print","author":"林晚舟"}"#).unwrap();
        assert_eq!(p.schema_version, COMPILE_SCHEMA_VERSION);
        assert_eq!(p.formats, vec!["pdf"]);
        assert_eq!(p.bilingual, "zh");
        // newer schema rejected, invalid values rejected
        assert!(CompilePreset::from_json(
            r#"{"schema_version":99,"name":"x"}"#).is_err());
        assert!(CompilePreset::from_json(
            r#"{"schema_version":1,"name":"x","formats":["exe"]}"#).is_err());
        assert!(CompilePreset::from_json(
            r#"{"schema_version":1,"name":"x","include_scope":"collection"}"#).is_err());
        assert!(CompilePreset::from_json("not json").is_err());
    }

    #[test]
    fn preset_roundtrip_storage_and_inheritance() {
        let dir = std::env::temp_dir()
            .join(format!("ns-preset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut p = CompilePreset::builtin("ebook");
        p.name = "某出版社 A5 投稿模板".into();
        p.filter_statuses = vec!["Final".into()];
        p.body_pt = 10.5;
        let path = save_preset_to(&dir, &p).unwrap();
        assert!(path.is_file());
        // restart-equivalent: re-read from disk
        let (list, errs) = list_presets_in(&dir, "project");
        assert!(errs.is_empty(), "{errs:?}");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "某出版社 A5 投稿模板");
        assert_eq!(list[0].scope, "project");
        // inheritance: project author fills in, preset body_pt wins
        let mut base = ExportOptions::base();
        base.author = "项目作者".into();
        let o = list[0].resolve_options(&base);
        assert_eq!(o.author, "项目作者");
        assert_eq!(o.metrics().body_pt, 10.5);
        assert!(list[0].preview_summary(&base).contains("状态过滤 Final"));
        delete_preset_in(&dir, "某出版社 A5 投稿模板").unwrap();
        assert!(list_presets_in(&dir, "project").0.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn placeholders_and_date_and_cancel() {
        let ctx = PlaceholderCtx {
            project_title: "雾港来信".into(), author: "林晚舟".into(),
            chapter_title: "雾港".into(), chapter_number: 3,
            scene_title: "抵达".into(), word_count: 12345,
            date: date_string(1_767_225_600), page: 7,
            volume: "上卷".into(), part: "第一部".into(), version: "v2".into(),
        };
        assert_eq!(ctx.date, "2026-01-01");
        assert_eq!(
            expand_placeholders(
                "《{project_title}》{author} 第{chapter_number}章 {chapter_title}/{scene_title} {word_count}字 {date} p{page} {volume} {part} {version} {unknown}",
                &ctx),
            "《雾港来信》林晚舟 第3章 雾港/抵达 12345字 2026-01-01 p7 上卷 第一部 v2 {unknown}");
        let tok = CancelToken::new();
        assert!(tok.check().is_ok());
        tok.cancel();
        assert!(tok.check().is_err());
        let prog = CompileProgress { done: 250, total: 500, current: "x".into() };
        assert_eq!(prog.fraction(), 0.5);
    }

    #[test]
    fn manifest_record_and_preserve() {
        let dir = std::env::temp_dir()
            .join(format!("ns-manifest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let entry = ManifestEntry {
            file: "book.pdf".into(), format: "pdf".into(),
            preset_name: "投稿版".into(), template: "submission".into(),
            template_version: 1, scene_order: vec!["s1".into()],
            chapter_titles: vec!["第1章 雾港".into()], word_count: 100,
            exported_at: 1_767_225_600, exported_date: "2026-01-01".into(),
            file_bytes: 42, font_embedding: FONT_OFL_NOTE.into(),
            warnings: vec![], validation: "ok".into(),
        };
        let path = record_manifest(&dir, "雾港来信", vec![entry.clone()]).unwrap();
        let mut e2 = entry.clone(); e2.file = "book.epub".into(); e2.format = "epub".into();
        record_manifest(&dir, "雾港来信", vec![e2]).unwrap();
        let m: ExportManifest =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(m.entries.len(), 2);
        assert!(m.entries[0].font_embedding.contains("OFL"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
