//! Whole-book export from a project (MD/TXT/DOCX/PDF/ODT), export
//! preview, and DOCX/ODT/MD import into a project or as a new project.

use super::compile::*;
use super::document::{build_docx_book, build_odt_book};
use super::formats;
use super::import::{parse_document_file, ImportedBook};
use super::model::*;
use super::pdf::build_pdf_book;
use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::Result;
use std::path::{Path, PathBuf};

impl Project {
    /// Assemble the format-neutral book document: chapters in order,
    /// scene paragraphs, `![alt](path)` image references resolved
    /// against the project directory / `Assets/`, and
    /// `Assets/cover.*` as the cover image when present.
    pub fn assemble_book(&self) -> BookDoc {
        self.assemble_book_scoped(None, false)
    }

    /// Assemble with an optional scene scope (R-02 collection
    /// export). `scope` = ordered scene ids; `collection_order`
    /// preserves that exact order (chapters repeat as headings when
    /// scenes interleave), otherwise scenes group under their
    /// chapters in manuscript order. Scenes with
    /// compile_include=0 (R-03) are always excluded.
    /// Body text under revision/AI export modes (R-14/R-30).
    /// AI exclusion first (offsets are against the original
    /// body), then revision marks; stale anchors are noted,
    /// never spliced at wrong offsets.
    pub fn export_body_text(&self, scene_id: &str, lang: &str,
                            revision_mode: &str, ai_mode: &str) -> String {
        let body = self.ai_export_text(scene_id, lang, ai_mode);
        if revision_mode != "show" { return body; }
        if ai_mode == "all" {
            return self.revision_export_text(scene_id, lang, "show");
        }
        let ops: Vec<crate::store::RevisionOp> = self.revision_ops(Some(scene_id))
            .into_iter().filter(|o| o.lang == lang).collect();
        crate::store::render_revision_text(&body, &ops, "show")
    }

    pub fn assemble_book_scoped(&self, scope: Option<&[String]>,
                                collection_order: bool) -> BookDoc {
        self.assemble_book_scoped_modes(scope, collection_order, "final", "all")
    }

    pub fn assemble_book_scoped_modes(&self, scope: Option<&[String]>,
                                collection_order: bool,
                                revision_mode: &str, ai_mode: &str) -> BookDoc {
        let cover_image = ["png", "jpg", "jpeg", "gif"]
            .iter()
            .find_map(|ext| {
                load_image(&self.dir.join("Assets").join(format!("cover.{ext}")), "")
            });
        let mut doc = BookDoc {
            title: self.meta.name.clone(),
            description: self.meta.description.clone(),
            cover_image,
            chapters: Vec::new(),
            ..Default::default()
        };
        let excluded = self.compile_excluded_scene_ids();
        let chapters = self.chapters();
        let chapter_index = |id: &str| chapters.iter().position(|c| c.id == id);
        let scene_blocks = |project: &Self, scene_id: &str| -> Vec<Block> {
            let mut blocks = Vec::new();
            let body = project.export_body_text(scene_id, "zh",
                                                revision_mode, ai_mode);
            for para in split_paragraphs(&body) {
                project.push_para_blocks(&para, &mut blocks);
            }
            blocks
        };
        match scope {
            None => {
                for (i, ch) in chapters.iter().enumerate() {
                    let mut blocks: Vec<Block> = Vec::new();
                    for sc in self.scenes(&ch.id) {
                        if excluded.contains(&sc.id) { continue; }
                        blocks.extend(scene_blocks(self, &sc.id));
                    }
                    doc.chapters.push(BookChapter {
                        title: format!("第{}章 {}", i + 1, ch.title),
                        blocks,
                    });
                }
            }
            Some(ids) => {
                let all = self.all_scenes();
                let mut ordered: Vec<&Scene> = ids.iter()
                    .filter(|id| !excluded.contains(*id))
                    .filter_map(|id| all.iter().find(|sc| &sc.id == id))
                    .collect();
                if !collection_order {
                    let order: std::collections::HashMap<&str, usize> = all.iter()
                        .enumerate().map(|(i, sc)| (sc.id.as_str(), i)).collect();
                    ordered.sort_by_key(|sc| order.get(sc.id.as_str()).copied()
                        .unwrap_or(usize::MAX));
                }
                // Group consecutive scenes of one chapter under one
                // heading; interleaved chapters repeat the heading
                // so collection order is preserved exactly.
                let mut current_chapter = String::new();
                for sc in ordered {
                    if sc.chapter_id != current_chapter {
                        current_chapter = sc.chapter_id.clone();
                        let idx = chapter_index(&sc.chapter_id).unwrap_or(0);
                        let title = chapters.get(idx).map(|c| c.title.clone())
                            .unwrap_or_default();
                        doc.chapters.push(BookChapter {
                            title: format!("第{}章 {}", idx + 1, title),
                            blocks: Vec::new(),
                        });
                    }
                    let blocks = scene_blocks(self, &sc.id);
                    if let Some(last) = doc.chapters.last_mut() {
                        last.blocks.extend(blocks);
                    }
                }
            }
        }
        self.append_research_appendix(&mut doc);
        doc
    }

    /// v0.9.2 R-04: Research is excluded from compile/export by
    /// default; only items explicitly opted in appear, as an
    /// appendix chapter at the end.
    fn append_research_appendix(&self, doc: &mut BookDoc) {
        let items = self.research_compile_items();
        if items.is_empty() { return; }
        let mut blocks = Vec::new();
        for item in items {
            blocks.push(Block::SceneHeading(item.title.clone()));
            if !item.url.is_empty() {
                blocks.push(Block::Para(format!("来源：{}", item.url)));
            }
            for para in split_paragraphs(&item.body) {
                blocks.push(Block::Para(para.replace('\n', " ")));
            }
        }
        doc.chapters.push(BookChapter {
            title: "附录 Research 研究资料（显式加入编译）".into(),
            blocks,
        });
    }

    /// Split one paragraph around `![alt](path)` image references.
    /// Resolvable images become image blocks; unresolvable references
    /// stay as literal text (never silently dropped).
    fn push_para_blocks(&self, para: &str, blocks: &mut Vec<Block>) {
        let mut rest = para;
        loop {
            let Some(start) = rest.find("![") else { break };
            let Some(mid) = rest[start..].find("](") else { break };
            let alt = &rest[start + 2..start + mid];
            let after = &rest[start + mid + 2..];
            let Some(end) = after.find(')') else { break };
            let target = after[..end].trim();
            let image = self.resolve_image(target, alt);
            match image {
                Some(img) => {
                    let before = rest[..start].trim();
                    if !before.is_empty() {
                        blocks.push(Block::Para(before.replace('\n', " ")));
                    }
                    blocks.push(Block::Image(img));
                    rest = &after[end + 1..];
                }
                None => break, // keep the whole paragraph as text
            }
        }
        let tail = rest.trim();
        if !tail.is_empty() {
            blocks.push(Block::Para(tail.replace('\n', " ")));
        }
    }

    fn resolve_image(&self, target: &str, alt: &str) -> Option<BookImage> {
        if target.is_empty() || target.starts_with("http://") || target.starts_with("https://") {
            return None; // local-first: never fetch remote images
        }
        let candidates = [
            PathBuf::from(target),
            self.dir.join(target),
            self.dir.join("Assets").join(target),
            self.dir.join("Assets").join(
                Path::new(target).file_name().unwrap_or_default(),
            ),
        ];
        candidates.iter().find_map(|p| load_image(p, alt))
    }

    /// Structure preview for the export panel (computed on demand,
    /// not per frame): chapter/scene/word counts and the estimated
    /// page count under the chosen template.
    pub fn export_preview(&self, opts: &ExportOptions) -> ExportPreview {
        self.export_preview_scoped(opts, None, false)
    }

    pub fn export_preview_scoped(&self, opts: &ExportOptions,
                                 scope: Option<&[String]>,
                                 collection_order: bool) -> ExportPreview {
        let doc = self.assemble_book_scoped_modes(
            scope, collection_order, &opts.revision_mode, &opts.ai_content_mode);
        let excluded = self.compile_excluded_scene_ids();
        let scene_count: usize = match scope {
            Some(ids) => ids.iter().filter(|id| !excluded.contains(*id)).count(),
            None => self.all_scenes().iter()
                .filter(|sc| !excluded.contains(&sc.id)).count(),
        };
        let chapters: Vec<(String, usize)> = doc
            .chapters
            .iter()
            .map(|ch| {
                let cfg = self.word_count_config();
                let words = ch
                    .blocks
                    .iter()
                    .map(|b| crate::store::count_words_cfg(&b.plain_text(), &cfg))
                    .sum();
                (ch.title.clone(), words)
            })
            .collect();
        ExportPreview {
            title: doc.title.clone(),
            chapter_count: doc.chapters.len(),
            scene_count,
            total_words: chapters.iter().map(|c| c.1).sum(),
            paragraph_count: doc.paragraph_count(),
            image_count: doc.image_count(),
            estimated_pages: estimate_pages(&doc, opts),
            template_label: opts.template.label().to_string(),
            template_description: opts.template.description().to_string(),
            chapters,
        }
    }

    fn export_path(&self, opts: &ExportOptions, ext: &str) -> Result<PathBuf> {
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        Ok(dir.join(format!(
            "{}-{}.{}",
            slugify(&self.meta.name),
            opts.template.id(),
            ext
        )))
    }

    pub fn export_docx_with_options(&mut self, opts: &ExportOptions) -> Result<PathBuf> {
        self.export_docx_with_options_scoped(opts, None, false)
    }

    pub fn export_docx_with_options_scoped(&mut self, opts: &ExportOptions,
        scope: Option<&[String]>, collection_order: bool) -> Result<PathBuf> {
        let doc = self.assemble_book_scoped_modes(scope, collection_order, &opts.revision_mode, &opts.ai_content_mode);
        let bytes = build_docx_book(&doc, opts);
        let validation = formats::validate_office(&bytes, "docx")?;
        let path = self.export_path(opts, "docx")?;
        atomic_write(&path, &bytes)?;
        self.record_export_manifest(&path, "docx", opts, &doc, &[], &validation, "");
        self.log_activity(&format!("导出全书（docx · {}）", opts.template.label()));
        Ok(path)
    }

    pub fn export_odt_with_options(&mut self, opts: &ExportOptions) -> Result<PathBuf> {
        self.export_odt_with_options_scoped(opts, None, false)
    }

    pub fn export_odt_with_options_scoped(&mut self, opts: &ExportOptions,
        scope: Option<&[String]>, collection_order: bool) -> Result<PathBuf> {
        let doc = self.assemble_book_scoped_modes(scope, collection_order, &opts.revision_mode, &opts.ai_content_mode);
        let bytes = build_odt_book(&doc, opts);
        let validation = formats::validate_office(&bytes, "odt")?;
        let path = self.export_path(opts, "odt")?;
        atomic_write(&path, &bytes)?;
        self.record_export_manifest(&path, "odt", opts, &doc, &[], &validation, "");
        self.log_activity(&format!("导出全书（odt · {}）", opts.template.label()));
        Ok(path)
    }

    /// PDF export embeds a subset of the system CJK font and runs
    /// the `verify_pdf` self-check before writing; the activity log
    /// records page count and subset size.
    pub fn export_pdf_with_options(&mut self, opts: &ExportOptions) -> Result<PathBuf> {
        self.export_pdf_with_options_scoped(opts, None, false)
    }

    pub fn export_pdf_with_options_scoped(&mut self, opts: &ExportOptions,
        scope: Option<&[String]>, collection_order: bool) -> Result<PathBuf> {
        let doc = self.assemble_book_scoped_modes(scope, collection_order, &opts.revision_mode, &opts.ai_content_mode);
        let (bytes, check, font_note) = build_pdf_book(&doc, opts)?;
        let path = self.export_path(opts, "pdf")?;
        atomic_write(&path, &bytes)?;
        self.record_export_manifest(&path, "pdf", opts, &doc, &[],
            &format!("PDF 自检通过（{} 页，嵌入字体+ToUnicode）", check.pages), &font_note);
        self.log_activity(&format!(
            "导出全书（pdf · {} · {} 页 · {} 字节 · 嵌入字体 {}）",
            opts.template.label(),
            check.pages,
            check.file_bytes,
            font_note
        ));
        Ok(path)
    }

    pub fn export_docx(&mut self) -> Result<PathBuf> {
        self.export_docx_with_options(&ExportOptions::default())
    }
    pub fn export_odt(&mut self) -> Result<PathBuf> {
        self.export_odt_with_options(&ExportOptions::default())
    }
    pub fn export_pdf(&mut self) -> Result<PathBuf> {
        self.export_pdf_with_options(&ExportOptions::default())
    }

    pub fn export_book(&mut self, format: &str) -> Result<PathBuf> {
        self.export_book_scoped(format, None, false)
    }

    /// MD/TXT export with optional collection scope (see
    /// `assemble_book_scoped` for ordering semantics).
    pub fn export_book_scoped(&mut self, format: &str, scope: Option<&[String]>,
                              collection_order: bool) -> Result<PathBuf> {
        let ext = if format == "txt" { "txt" } else { "md" };
        let chapters = self.chapters();
        let excluded = self.compile_excluded_scene_ids();
        let mut out = String::with_capacity(4096 + chapters.len() * 8192);
        if ext == "md" {
            out.push_str(&format!("# {}\n\n", self.meta.name));
            if !self.meta.description.is_empty() {
                out.push_str(&format!("> {}\n\n", self.meta.description));
            }
        } else {
            out.push_str(&format!("{}\n\n", self.meta.name));
        }
        let heading = |out: &mut String, i: usize, title: &str| {
            if ext == "md" {
                out.push_str(&format!("## 第{}章 {}\n\n", i + 1, title));
            } else {
                out.push_str(&format!("第{}章 {}\n\n", i + 1, title));
            }
        };
        match scope {
            None => {
                for (i, ch) in chapters.iter().enumerate() {
                    heading(&mut out, i, &ch.title);
                    for sc in self.scenes(&ch.id) {
                        if excluded.contains(&sc.id) { continue; }
                        let body = self.read_scene_body(&sc.id, "zh");
                        if !body.trim().is_empty() {
                            out.push_str(body.trim());
                            out.push_str("\n\n");
                        }
                    }
                }
            }
            Some(ids) => {
                let all = self.all_scenes();
                let mut ordered: Vec<&Scene> = ids.iter()
                    .filter(|id| !excluded.contains(*id))
                    .filter_map(|id| all.iter().find(|sc| &sc.id == id))
                    .collect();
                if !collection_order {
                    let order: std::collections::HashMap<&str, usize> = all.iter()
                        .enumerate().map(|(i, sc)| (sc.id.as_str(), i)).collect();
                    ordered.sort_by_key(|sc| order.get(sc.id.as_str()).copied()
                        .unwrap_or(usize::MAX));
                }
                let mut current_chapter = String::new();
                for sc in ordered {
                    if sc.chapter_id != current_chapter {
                        current_chapter = sc.chapter_id.clone();
                        let idx = chapters.iter()
                            .position(|c| c.id == sc.chapter_id).unwrap_or(0);
                        let title = chapters.get(idx).map(|c| c.title.clone())
                            .unwrap_or_default();
                        heading(&mut out, idx, &title);
                    }
                    let body = self.read_scene_body(&sc.id, "zh");
                    if !body.trim().is_empty() {
                        out.push_str(body.trim());
                        out.push_str("\n\n");
                    }
                }
            }
        }
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        let suffix = if scope.is_some() { "-collection" } else { "" };
        let path = dir.join(format!("{}{}.{}", slugify(&self.meta.name), suffix, ext));
        atomic_write(&path, out.as_bytes())?;
        self.log_activity(&format!("导出全书（{ext}{}）",
            if scope.is_some() { " · 集合范围" } else { "" }));
        Ok(path)
    }

    pub(crate) fn scene_bodies(&self) -> Vec<(Chapter, Scene, String, String)> {
        let mut out = Vec::new();
        for ch in self.chapters() {
            for sc in self.scenes(&ch.id) {
                let zh = self.read_scene_body(&sc.id, "zh");
                let en = self.read_scene_body(&sc.id, "en");
                out.push((ch.clone(), sc, zh, en));
            }
        }
        out
    }

    /// Import a .docx/.odt/.md file as new chapters of this project.
    /// Preface paragraphs (before the first heading) become a 前言
    /// chapter so nothing is lost.
    pub fn import_document_as_chapters(&mut self, path: &Path) -> Result<Vec<Chapter>> {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if ext == "md" || ext == "markdown" || ext == "txt" {
            // Markdown extension syntax (## chapter / ### scene);
            // plain legacy files still parse the same way.
            let book = parse_document_file(path)?;
            if book.chapters.len() <= 1 && book.preface.is_empty() {
                return Ok(vec![self.import_markdown(path)?]);
            }
            let before: std::collections::HashSet<String> =
                self.chapters().iter().map(|c| c.id.clone()).collect();
            self.import_book_with_report(&book)?;
            return Ok(self.chapters().into_iter()
                .filter(|c| !before.contains(&c.id)).collect());
        }
        let book = parse_document_file(path)?;
        let before: std::collections::HashSet<String> =
            self.chapters().iter().map(|c| c.id.clone()).collect();
        self.import_book_with_report(&book)?;
        Ok(self.chapters().into_iter()
            .filter(|c| !before.contains(&c.id)).collect())
    }

    fn import_book_chapters(
        &mut self,
        book: &ImportedBook,
        preface_as_chapter: bool,
    ) -> Result<Vec<Chapter>> {
        let mut created = Vec::new();
        if preface_as_chapter && !book.preface.is_empty() {
            let ch = self.add_chapter("前言")?;
            let sc = self.add_scene(&ch.id, "场景 1")?;
            self.write_scene_body(&sc.id, "zh", &book.preface.join("\n\n"))?;
            created.push(ch);
        }
        for imported in &book.chapters {
            let title = if imported.title.trim().is_empty() {
                "未命名章节"
            } else {
                imported.title.trim()
            };
            let ch = self.add_chapter(title)?;
            if imported.scenes.is_empty() {
                self.add_scene(&ch.id, "场景 1")?;
            }
            for scene in &imported.scenes {
                let sc = self.add_scene(&ch.id, &scene.title)?;
                if !scene.paras.is_empty() {
                    self.write_scene_body(&sc.id, "zh", &scene.paras.join("\n\n"))?;
                }
            }
            created.push(ch);
        }
        anyhow::ensure!(!created.is_empty(), "导入文件里没有可导入的章节或正文");
        self.log_activity(&format!(
            "导入文档为 {} 个新章节{}",
            created.len(),
            book.title.as_ref().map(|t| format!("（《{t}》）")).unwrap_or_default()
        ));
        Ok(created)
    }
}

/// Import a .docx/.odt/.md file as a brand-new project under `root`
/// (never overwrites an existing project). The document title
/// becomes the project name, preface paragraphs the description.
pub fn import_document_as_project(root: &Path, path: &Path) -> Result<ProjectInfo> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let _ = ext;
    // Parse fully BEFORE creating anything: a bad file leaves no
    // half-created project behind (R-21).
    let book = parse_document_file(path)?;
    anyhow::ensure!(!book.chapters.is_empty() || !book.preface.is_empty(),
        "导入文件里没有可导入的章节或正文");
    let title = book
        .title
        .clone()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "导入项目".into())
        });
    let description = book.preface.join("\n");
    let mut project = Project::create(root, &title, &description, "中文", 0)?;
    let dir = project.dir.clone();
    let mut book = book;
    book.preface.clear(); // preface already became the description
    match project.import_book_with_report(&book) {
        Ok(_) => Ok(ProjectInfo { dir: project.dir.clone(), meta: project.meta.clone() }),
        Err(e) => {
            drop(project);
            let _ = std::fs::remove_dir_all(&dir);
            Err(e.context("导入为新项目失败，已删除半成品项目目录"))
        }
    }
}

// ---------------------------------------------------- v0.9.0 Compile

#[derive(Clone, Debug, Default)]
pub struct CompileOutcome {
    pub files: Vec<PathBuf>,
    pub manifest_path: Option<PathBuf>,
    pub snapshot_path: Option<PathBuf>,
    pub preflight: PreflightReport,
    pub validations: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ImportReport {
    pub chapters: usize,
    pub scenes: usize,
    pub chars: usize,
    pub footnotes: usize,
    pub annotations: usize,
    pub images: usize,
    pub warnings: Vec<String>,
}
impl ImportReport {
    pub fn summary(&self) -> String {
        format!("导入完成：{} 章 / {} 场景 / {} 字，脚注 {} 条，批注 {} 条，图片 {} 张{}",
            self.chapters, self.scenes, self.chars, self.footnotes,
            self.annotations, self.images,
            if self.warnings.is_empty() { String::new() }
            else { format!("；{}", self.warnings.join("；")) })
    }
}

impl Project {
    pub(crate) fn record_export_manifest(&self, path: &Path, format: &str,
        opts: &ExportOptions, doc: &BookDoc, scene_order: &[String],
        validation: &str, font_note: &str) {
        let entry = ManifestEntry {
            file: path.file_name().map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            format: format.to_string(),
            preset_name: String::new(),
            template: opts.template.id().to_string(),
            template_version: COMPILE_SCHEMA_VERSION,
            scene_order: scene_order.to_vec(),
            chapter_titles: doc.chapters.iter().map(|c| c.title.clone()).collect(),
            word_count: doc.chapters.iter().flat_map(|c| c.blocks.iter())
                        .map(|b| crate::store::count_words_cfg(&b.plain_text(), &self.word_count_config())).sum(),
            exported_at: now_secs(),
            exported_date: date_string(now_secs()),
            file_bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
            font_embedding: if font_note.is_empty() {
                "未嵌入字体（声明字体名，由阅读器匹配）".into()
            } else {
                format!("{font_note}；{FONT_OFL_NOTE}")
            },
            warnings: Vec::new(),
            validation: validation.to_string(),
        };
        let _ = record_manifest(&self.dir.join("Exports"), &self.meta.name, vec![entry]);
    }

    // ---- preset storage (project + global) ----

    pub fn list_compile_presets(&self, data_root: &Path)
        -> (Vec<CompilePreset>, Vec<String>) {
        let (mut project, mut errs) =
            list_presets_in(&project_presets_dir(&self.dir), "project");
        let (global, gerrs) = list_presets_in(&global_presets_dir(data_root), "global");
        errs.extend(gerrs);
        // project presets shadow same-named global ones
        for g in global {
            if !project.iter().any(|p| p.name == g.name) { project.push(g); }
        }
        (project, errs)
    }

    pub fn save_compile_preset(&mut self, preset: &CompilePreset,
                               global_root: Option<&Path>) -> Result<PathBuf> {
        match global_root {
            Some(root) => save_preset_to(&global_presets_dir(root), preset),
            None => {
                self.ensure_writable("保存项目级编译预设")?;
                save_preset_to(&project_presets_dir(&self.dir), preset)
            }
        }
    }

    pub fn delete_compile_preset(&mut self, name: &str,
                                 global_root: Option<&Path>) -> Result<()> {
        match global_root {
            Some(root) => delete_preset_in(&global_presets_dir(root), name),
            None => {
                self.ensure_writable("删除项目级编译预设")?;
                delete_preset_in(&project_presets_dir(&self.dir), name)
            }
        }
    }

    /// Scenes selected by a preset: scope (all/collection/selected)
    /// then filters (status/label/compile_include). Order preserved.
    pub fn compile_scene_ids(&self, preset: &CompilePreset) -> Vec<String> {
        let excluded = self.compile_excluded_scene_ids();
        let mut ids: Vec<String> = match preset.include_scope.as_str() {
            "collection" => self.collection_export_scene_ids(
                &preset.collection_id, preset.collection_order),
            "selected" => preset.selected_scene_ids.clone(),
            _ => self.all_scenes().iter().map(|s| s.id.clone()).collect(),
        };
        if preset.respect_compile_include {
            ids.retain(|id| !excluded.contains(id));
        }
        if !preset.filter_statuses.is_empty() || !preset.filter_labels.is_empty() {
            let all = self.all_scenes();
            ids.retain(|id| {
                let Some(sc) = all.iter().find(|s| &s.id == id) else { return false };
                if !preset.filter_statuses.is_empty()
                    && !preset.filter_statuses.iter().any(|s| s == &sc.status) {
                    return false;
                }
                if !preset.filter_labels.is_empty() {
                    let meta = self.entity_meta("scene", id);
                    if !preset.filter_labels.iter().any(|l| meta.label.contains(l.as_str())) {
                        return false;
                    }
                }
                true
            });
        }
        ids
    }

    /// Classify one markdown paragraph into IR blocks (quote/table/
    /// footnote-def/separator/image/para). Footnote definitions are
    /// collected at chapter end by the caller via Block::Footnote.
    fn para_to_blocks(&self, para: &str, blocks: &mut Vec<Block>) {
        let t = para.trim();
        if t == "---" || t == "***" {
            blocks.push(Block::Separator(String::new()));
            return;
        }
        if let Some(rest) = t.strip_prefix("[^") {
            if let Some((label, def)) = rest.split_once("]:") {
                blocks.push(Block::Footnote {
                    label: label.trim().to_string(), text: def.trim().to_string(),
                });
                return;
            }
        }
        if t.starts_with('>') {
            let quote = t.lines()
                .map(|l| l.trim().trim_start_matches('>').trim())
                .collect::<Vec<_>>().join("\n");
            blocks.push(Block::Quote(quote));
            return;
        }
        if t.starts_with('|') && t.contains('\n') {
            let rows: Vec<Vec<String>> = t.lines()
                .filter(|l| !l.trim().trim_matches(['|', '-', ' ', ':']).is_empty()
                    || l.contains(|c: char| c.is_alphanumeric()))
                .filter(|l| !l.chars().all(|c| matches!(c, '|' | '-' | ' ' | ':')))
                .map(|l| l.trim().trim_matches('|')
                    .split('|').map(|c| c.trim().to_string()).collect())
                .collect();
            if rows.len() > 1 {
                blocks.push(Block::Table(rows));
                return;
            }
        }
        self.push_para_blocks(para, blocks);
    }

    /// Assemble the book for a compile preset. `lang_override`
    /// forces zh/en (separate-volumes mode). Checks the cancel
    /// token between scenes (chunked progress for 500k chars).
    pub fn assemble_book_compile(&self, preset: &CompilePreset,
        opts: &ExportOptions, lang_override: Option<&str>,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(CompileProgress)) -> Result<(BookDoc, Vec<String>)> {
        let scene_ids = self.compile_scene_ids(preset);
        let chapters = self.chapters();
        let all = self.all_scenes();
        let cover_image = ["png", "jpg", "jpeg", "gif"].iter().find_map(|ext| {
            load_image(&self.dir.join("Assets").join(format!("cover.{ext}")), "")
        });
        let author = if opts.anonymous { String::new() }
            else { opts.author.clone() };
        let mut doc = BookDoc {
            title: self.meta.name.clone(),
            description: self.meta.description.clone(),
            cover_image,
            chapters: Vec::new(),
            author,
            language: opts.language.clone(),
            keywords: opts.keywords.clone(),
            copyright: opts.copyright.clone(),
            version_label: opts.version_label.clone(),
        };
        let total_words: usize = scene_ids.iter()
            .map(|id| count_words(&self.read_scene_body(id, "zh"))).sum();
        let lang_mode = lang_override.unwrap_or(&preset.bilingual);
        let mut current_chapter = String::new();
        let mut first_scene_in_chapter = true;
        for (done, scene_id) in scene_ids.iter().enumerate() {
            cancel.check()?;
            progress(CompileProgress {
                done, total: scene_ids.len(),
                current: format!("组装场景 {}/{}", done + 1, scene_ids.len()),
            });
            let Some(sc) = all.iter().find(|s| &s.id == scene_id) else { continue };
            if sc.chapter_id != current_chapter {
                current_chapter = sc.chapter_id.clone();
                first_scene_in_chapter = true;
                let idx = chapters.iter().position(|c| c.id == sc.chapter_id)
                    .unwrap_or(0);
                let raw_title = chapters.get(idx).map(|c| c.title.clone())
                    .unwrap_or_default();
                let ctx = PlaceholderCtx {
                    project_title: self.meta.name.clone(),
                    author: doc.author.clone(),
                    chapter_title: raw_title.clone(),
                    chapter_number: idx + 1,
                    scene_title: sc.title.clone(),
                    word_count: total_words,
                    date: date_string(now_secs()),
                    version: opts.version_label.clone(),
                    ..Default::default()
                };
                doc.chapters.push(BookChapter {
                    title: expand_placeholders(&opts.chapter_title_template, &ctx),
                    blocks: Vec::new(),
                });
            }
            let mut blocks: Vec<Block> = Vec::new();
            if !first_scene_in_chapter && !opts.scene_separator.trim().is_empty() {
                blocks.push(Block::Separator(opts.scene_separator.clone()));
            }
            first_scene_in_chapter = false;
            if opts.show_scene_titles {
                blocks.push(Block::SceneHeading(sc.title.clone()));
            }
            let zh = self.export_body_text(scene_id, "zh",
                                           &opts.revision_mode, &opts.ai_content_mode);
            let en = self.export_body_text(scene_id, "en",
                                           &opts.revision_mode, &opts.ai_content_mode);
            let bodies: Vec<String> = match lang_mode {
                "en" => vec![en.clone()],
                "parallel" => {
                    // Interleave zh/en paragraphs (对照).
                    let zps = split_paragraphs(&zh);
                    let eps = split_paragraphs(&en);
                    let mut out = Vec::new();
                    for i in 0..zps.len().max(eps.len()) {
                        if let Some(z) = zps.get(i) { out.push(z.clone()); }
                        if let Some(e) = eps.get(i) { out.push(format!("[EN] {e}")); }
                    }
                    out
                }
                _ => split_paragraphs(&zh),
            };
            let paras: Vec<String> = if lang_mode == "parallel" {
                bodies
            } else {
                bodies.iter().flat_map(|b| split_paragraphs(b)).collect()
            };
            for para in &paras {
                self.para_to_blocks(para, &mut blocks);
            }
            if opts.include_annotations {
                for ann in self.annotations(scene_id) {
                    blocks.push(Block::Footnote {
                        label: "批注".into(),
                        text: format!("「{}」{}", ann.quote, ann.note),
                    });
                }
            }
            if let Some(last) = doc.chapters.last_mut() {
                last.blocks.extend(blocks);
            }
        }
        self.append_research_appendix(&mut doc);
        progress(CompileProgress {
            done: scene_ids.len(), total: scene_ids.len(),
            current: "组装完成".into(),
        });
        Ok((doc, scene_ids))
    }

    /// Compile preflight (R-19/R-20): empty/untranslated scenes,
    /// missing images, broken local links, low-res images, missing
    /// glyphs / font, unsaved-content hint. Report-only.
    pub fn compile_preflight(&self, preset: &CompilePreset,
                             opts: &ExportOptions, has_unsaved: bool)
        -> PreflightReport {
        let scene_ids = self.compile_scene_ids(preset);
        let chapters = self.chapters();
        let all = self.all_scenes();
        let mut report = PreflightReport {
            scene_count: scene_ids.len(), ..Default::default()
        };
        let mut chapter_set = std::collections::HashSet::new();
        if has_unsaved {
            report.issues.push(PreflightIssue {
                kind: "unsaved".into(),
                message: "有未保存内容，编译将使用磁盘上的已保存版本（请先保存）".into(),
                chapter_title: String::new(), scene_title: String::new(),
                blocking: false,
            });
        }
        for scene_id in &scene_ids {
            let Some(sc) = all.iter().find(|s| &s.id == scene_id) else { continue };
            chapter_set.insert(sc.chapter_id.clone());
            let ch_title = chapters.iter().find(|c| c.id == sc.chapter_id)
                .map(|c| c.title.clone()).unwrap_or_default();
            let zh = self.export_body_text(scene_id, "zh",
                                           &opts.revision_mode, &opts.ai_content_mode);
            let en = self.export_body_text(scene_id, "en",
                                           &opts.revision_mode, &opts.ai_content_mode);
            report.word_count += count_words(&zh);
            if zh.trim().is_empty() && en.trim().is_empty() {
                report.issues.push(PreflightIssue {
                    kind: "empty-scene".into(),
                    message: format!("空场景「{} / {}」", ch_title, sc.title),
                    chapter_title: ch_title.clone(), scene_title: sc.title.clone(),
                    blocking: false,
                });
            }
            if matches!(preset.bilingual.as_str(), "en" | "parallel" | "separate")
                && !zh.trim().is_empty() && en.trim().is_empty() {
                report.issues.push(PreflightIssue {
                    kind: "untranslated".into(),
                    message: format!("未翻译场景「{} / {}」（英文为空）", ch_title, sc.title),
                    chapter_title: ch_title.clone(), scene_title: sc.title.clone(),
                    blocking: false,
                });
            }
            // images + links
            let mut rest = zh.as_str();
            while let Some(pos) = rest.find("![") {
                rest = &rest[pos..];
                let Some(mid) = rest.find("](") else { break };
                let after = &rest[mid + 2..];
                let Some(end) = after.find(')') else { break };
                let target = after[..end].trim();
                match self.resolve_image(target, "") {
                    None => report.issues.push(PreflightIssue {
                        kind: "missing-image".into(),
                        message: format!("缺失图片 {target}（{} / {}）",
                            ch_title, sc.title),
                        chapter_title: ch_title.clone(),
                        scene_title: sc.title.clone(), blocking: false,
                    }),
                    Some(img) if img.width_px < 600 => {
                        report.issues.push(PreflightIssue {
                            kind: "low-res-image".into(),
                            message: format!("图片分辨率偏低 {}（{}px 宽，打印可能模糊）",
                                target, img.width_px),
                            chapter_title: ch_title.clone(),
                            scene_title: sc.title.clone(), blocking: false,
                        });
                    }
                    _ => {}
                }
                rest = &after[end + 1..];
            }
            // broken local markdown links [text](path)
            let mut rest = zh.as_str();
            while let Some(pos) = rest.find("](") {
                // skip image syntax (handled above)
                let is_image = pos > 0 && rest[..pos].ends_with('!');
                let after = &rest[pos + 2..];
                let Some(end) = after.find(')') else { break };
                let target = after[..end].trim();
                if !is_image && !target.is_empty()
                    && !target.starts_with("http") && !target.starts_with('#')
                    && !self.dir.join(target).exists()
                    && !std::path::Path::new(target).exists() {
                    report.issues.push(PreflightIssue {
                        kind: "broken-link".into(),
                        message: format!("损坏链接 {target}（{} / {}）",
                            ch_title, sc.title),
                        chapter_title: ch_title.clone(),
                        scene_title: sc.title.clone(), blocking: false,
                    });
                }
                rest = &after[end + 1..];
            }
        }
        report.chapter_count = chapter_set.len();
        // font / missing glyphs (only when a paged format is wanted)
        if preset.formats.iter().any(|f| f == "pdf" || f == "epub") {
            match super::font::find_cjk_font() {
                Err(e) => report.issues.push(PreflightIssue {
                    kind: "font-missing".into(),
                    message: format!("字体缺失：{e}"),
                    chapter_title: String::new(), scene_title: String::new(),
                    blocking: preset.formats.iter().any(|f| f == "pdf"),
                }),
                Ok(_) => {}
            }
        }
        let _ = opts;
        report
    }

    /// Safety snapshot before compiling: full backup zip under
    /// backups/ (restorable; export failure never touches the
    /// manuscript, this is belt-and-braces per R-19).
    pub fn pre_export_snapshot(&mut self) -> Result<PathBuf> {
        self.ensure_writable("导出前安全快照")?;
        let zip = self.build_backup_zip()?;
        let dir = self.dir.join("backups");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("pre-export-{}.zip", now_secs()));
        atomic_write(&path, &zip)?;
        Ok(path)
    }

    /// Safety snapshot from a read-only handle (v4.2.0 background
    /// compile); see build_backup_zip_detached.
    pub fn pre_export_snapshot_detached(&self) -> Result<PathBuf> {
        let zip = self.build_backup_zip_detached()?;
        let dir = self.dir.join("backups");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("pre-export-{}.zip", now_secs()));
        atomic_write(&path, &zip)?;
        Ok(path)
    }

    fn compile_output_path(&self, preset: &CompilePreset, format: &str,
                           lang_suffix: &str) -> Result<PathBuf> {
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        Ok(dir.join(format!("{}-{}{}{}.{}",
            slugify(&self.meta.name), slugify(&preset.name),
            if lang_suffix.is_empty() { String::new() }
            else { format!("-{lang_suffix}") },
            "", format)))
    }

    /// Batch compile (R-19): every format in the preset, bilingual
    /// separate-volumes expansion, per-format structural validation,
    /// manifest entries, cancellation between chunks. A failure in
    /// one format is reported and does not destroy other outputs or
    /// the project.
    pub fn compile(&mut self, preset: &CompilePreset,
                   project_base: &ExportOptions, has_unsaved: bool,
                   cancel: &CancelToken,
                   progress: &mut dyn FnMut(CompileProgress))
        -> Result<CompileOutcome> {
        self.ensure_writable("编译导出")?;
        let outcome = self.compile_inner(preset, project_base,
            has_unsaved, cancel, progress, false)?;
        if preset.revision_mode == "accept" {
            let _ = self.accept_all_revisions();
        }
        self.log_activity(&format!(
            "编译导出（预设「{}」· {} 个文件）", preset.name, outcome.files.len()));
        Ok(outcome)
    }

    /// v4.2.0 true-background compile: runs on a worker thread
    /// with a read-only project handle (assembly + format files +
    /// manifest + safety snapshot are file-layer / read-only DB).
    /// DB-mutating follow-ups (activity log, accept revisions)
    /// are the caller's job on the main handle after completion.
    /// Caller must verify writability before spawning.
    pub fn compile_detached(&self, preset: &CompilePreset,
                   project_base: &ExportOptions, has_unsaved: bool,
                   cancel: &CancelToken,
                   progress: &mut dyn FnMut(CompileProgress))
        -> Result<CompileOutcome> {
        self.compile_inner(preset, project_base, has_unsaved,
            cancel, progress, true)
    }

    fn compile_inner(&self, preset: &CompilePreset,
                   project_base: &ExportOptions, has_unsaved: bool,
                   cancel: &CancelToken,
                   progress: &mut dyn FnMut(CompileProgress),
                   detached: bool)
        -> Result<CompileOutcome> {
        let preset = preset.clone().validate()?;
        let opts = preset.resolve_options(project_base);
        let preflight = self.compile_preflight(&preset, &opts, has_unsaved);
        let mut outcome = CompileOutcome {
            preflight, ..Default::default()
        };
        if preset.safety_snapshot {
            outcome.snapshot_path = Some(if detached {
                self.pre_export_snapshot_detached()?
            } else {
                // compile() already verified writability; the
                // snapshot zip itself needs no DB write.
                let zip = self.build_backup_zip_detached()?;
                let dir = self.dir.join("backups");
                std::fs::create_dir_all(&dir)?;
                let path = dir.join(format!("pre-export-{}.zip", now_secs()));
                atomic_write(&path, &zip)?;
                path
            });
        }
        let langs: Vec<Option<&str>> = if preset.bilingual == "separate" {
            vec![Some("zh"), Some("en")]
        } else {
            vec![None]
        };
        let formats: Vec<String> = if preset.formats.is_empty() {
            vec!["pdf".into()]
        } else { preset.formats.clone() };
        let total = formats.len() * langs.len();
        let mut done = 0usize;
        let mut entries: Vec<ManifestEntry> = Vec::new();
        for lang in &langs {
            let (doc, scene_order) = self.assemble_book_compile(
                &preset, &opts, *lang, cancel, progress)?;
            for format in &formats {
                cancel.check()?;
                progress(CompileProgress {
                    done, total, current: format!("编译 {format}"),
                });
                let lang_suffix = lang.unwrap_or("");
                let (path, validation, font_note) = self.write_compiled_format(
                    &doc, &opts, &preset, format, lang_suffix)?;
                outcome.validations.push(format!("{format}: {validation}"));
                entries.push(ManifestEntry {
                    file: path.file_name()
                        .map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    format: format.clone(),
                    preset_name: preset.name.clone(),
                    template: opts.template.id().to_string(),
                    template_version: COMPILE_SCHEMA_VERSION,
                    scene_order: scene_order.clone(),
                    chapter_titles: doc.chapters.iter()
                        .map(|c| c.title.clone()).collect(),
                    word_count: doc.chapters.iter().flat_map(|c| c.blocks.iter())
                        .map(|b| crate::store::count_words_cfg(&b.plain_text(), &self.word_count_config())).sum(),
                    exported_at: now_secs(),
                    exported_date: date_string(now_secs()),
                    file_bytes: std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
                    font_embedding: if font_note.is_empty() {
                        "未嵌入字体（声明字体名，由阅读器匹配）".into()
                    } else {
                        format!("{font_note}；{FONT_OFL_NOTE}")
                    },
                    warnings: outcome.preflight.issues.iter()
                        .map(|i| i.message.clone()).collect(),
                    validation,
                });
                outcome.files.push(path);
                done += 1;
            }
        }
        progress(CompileProgress { done: total, total, current: "编译完成".into() });
        outcome.manifest_path = Some(record_manifest(
            &self.dir.join("Exports"), &self.meta.name, entries)?);
        Ok(outcome)
    }

    fn write_compiled_format(&self, doc: &BookDoc, opts: &ExportOptions,
        preset: &CompilePreset, format: &str, lang_suffix: &str)
        -> Result<(PathBuf, String, String)> {
        // v2.0.0 compress mode: true re-encode (decode, cap
        // long edge 1600px, PNG, keep smaller) on a clone.
        let compressed;
        let mut compress_notes: Vec<String> = Vec::new();
        let doc = if opts.image_mode == "compress" {
            compressed = {
                let mut d = doc.clone();
                let mut apply = |img: &mut super::model::BookImage,
                                 notes: &mut Vec<String>| {
                    let out = super::raster::reencode_compress(
                        &img.bytes, &img.ext, 1600);
                    notes.push(format!("{}：{}", img.name, out.note));
                    img.bytes = out.bytes;
                    img.ext = out.ext;
                    if out.width_px > 0 {
                        img.width_px = out.width_px;
                        img.height_px = out.height_px;
                    }
                };
                if let Some(cover) = &mut d.cover_image {
                    apply(cover, &mut compress_notes);
                }
                for ch in &mut d.chapters {
                    for b in &mut ch.blocks {
                        if let Block::Image(img) = b {
                            apply(img, &mut compress_notes);
                        }
                    }
                }
                d
            };
            &compressed
        } else { doc };
        let compress_note = compress_notes.join("；");
        // Scale image display via a scaled clone when requested.
        let scaled;
        let doc = if opts.image_mode == "scale" && opts.image_scale > 0.0
            && (opts.image_scale - 1.0).abs() > f32::EPSILON {
            scaled = {
                let mut d = doc.clone();
                for ch in &mut d.chapters {
                    for b in &mut ch.blocks {
                        if let Block::Image(img) = b {
                            img.width_px = ((img.width_px as f32) * opts.image_scale) as u32;
                            img.height_px = ((img.height_px as f32) * opts.image_scale) as u32;
                        }
                    }
                }
                d
            };
            &scaled
        } else { doc };
        match format {
            "pdf" => {
                let (bytes, check, note) = build_pdf_book(doc, opts)?;
                let path = self.compile_output_path(preset, "pdf", lang_suffix)?;
                atomic_write(&path, &bytes)?;
                Ok((path, format!("PDF 自检通过（{} 页）", check.pages), note))
            }
            "docx" => {
                let bytes = build_docx_book(doc, opts);
                let validation = formats::validate_office(&bytes, "docx")?;
                let path = self.compile_output_path(preset, "docx", lang_suffix)?;
                atomic_write(&path, &bytes)?;
                Ok((path, validation, compress_note.clone()))
            }
            "odt" => {
                let bytes = build_odt_book(doc, opts);
                let validation = formats::validate_office(&bytes, "odt")?;
                let path = self.compile_output_path(preset, "odt", lang_suffix)?;
                atomic_write(&path, &bytes)?;
                Ok((path, validation, compress_note.clone()))
            }
            "epub" => {
                // Embed subset CJK font when available (OFL note in
                // manifest); without a font, still export + warn.
                let (font, note) = match super::font::embed_subset(&doc.used_chars(opts)) {
                    Ok(f) => {
                        let note = format!("EPUB 嵌入 {} 子集 {} 字节",
                            f.family, f.subset_bytes.len());
                        (Some(formats::EpubFont {
                            bytes: f.subset_bytes, family: f.family, note: note.clone(),
                        }), note)
                    }
                    Err(e) => (None, format!("EPUB 未嵌入字体：{e}")),
                };
                let bytes = formats::build_epub(doc, opts, font.as_ref());
                let validation = formats::validate_epub(&bytes)?;
                let path = self.compile_output_path(preset, "epub", lang_suffix)?;
                atomic_write(&path, &bytes)?;
                Ok((path, validation, note))
            }
            "rtf" => {
                let bytes = formats::build_rtf(doc, opts);
                let path = self.compile_output_path(preset, "rtf", lang_suffix)?;
                atomic_write(&path, &bytes)?;
                Ok((path, "RTF 写出（无结构校验器）".into(), String::new()))
            }
            "html" if preset.html_split => {
                let dir = self.dir.join("Exports").join(format!(
                    "{}-{}-html{}", slugify(&self.meta.name), slugify(&preset.name),
                    if lang_suffix.is_empty() { String::new() }
                    else { format!("-{lang_suffix}") }));
                std::fs::create_dir_all(&dir)?;
                for (name, bytes) in formats::build_html_split(doc, opts) {
                    atomic_write(&dir.join(&name), &bytes)?;
                }
                Ok((dir.join("index.html"), "HTML 分章写出".into(), String::new()))
            }
            "html" => {
                let bytes = formats::build_html(doc, opts);
                let path = self.compile_output_path(preset, "html", lang_suffix)?;
                atomic_write(&path, &bytes)?;
                Ok((path, "HTML 单文件写出".into(), String::new()))
            }
            "fountain" => {
                let bytes = formats::build_fountain(doc, opts);
                let path = self.compile_output_path(preset, "fountain", lang_suffix)?;
                atomic_write(&path, &bytes)?;
                Ok((path, "Fountain 写出".into(), String::new()))
            }
            "md" => {
                let bytes = formats::build_markdown_ext(doc, opts);
                let path = self.compile_output_path(preset, "md", lang_suffix)?;
                atomic_write(&path, &bytes)?;
                Ok((path, "Markdown 扩展语法写出".into(), String::new()))
            }
            "txt" => {
                let mut out = format!("{}\n\n", doc.title);
                for ch in &doc.chapters {
                    out.push_str(&format!("{}\n\n", ch.title));
                    for b in &ch.blocks {
                        out.push_str(&b.plain_text());
                        out.push_str("\n\n");
                    }
                }
                let path = self.compile_output_path(preset, "txt", lang_suffix)?;
                atomic_write(&path, out.as_bytes())?;
                Ok((path, "TXT 写出".into(), String::new()))
            }
            other => anyhow::bail!("未知编译格式 {other}"),
        }
    }

    // ---- import preview / report / rollback (R-21) ----

    pub fn preview_import(path: &Path) -> Result<ImportedBook> {
        parse_document_file(path)
    }

    /// Import with preview data already parsed; on any failure the
    /// chapters created so far are removed (original project
    /// unchanged apart from recycle-bin entries from rollback).
    pub fn import_book_with_report(&mut self, book: &ImportedBook)
        -> Result<ImportReport> {
        self.ensure_writable("导入文档")?;
        anyhow::ensure!(
            !book.chapters.is_empty() || !book.preface.is_empty(),
            "导入文件里没有可导入的章节或正文（原项目未修改）");
        // Snapshot chapter ids to roll back precisely.
        let before: std::collections::HashSet<String> =
            self.chapters().iter().map(|c| c.id.clone()).collect();
        let result = self.import_book_chapters(book, true);
        let created = match result {
            Ok(c) => c,
            Err(e) => {
                for ch in self.chapters() {
                    if !before.contains(&ch.id) {
                        let _ = self.delete_chapter(&ch.id);
                    }
                }
                return Err(e.context("导入失败，已回滚新建章节，原项目不变"));
            }
        };
        let mut report = ImportReport {
            chapters: created.len(),
            scenes: book.scene_count(),
            chars: book.char_count(),
            footnotes: book.footnotes.len(),
            annotations: book.annotations.len(),
            images: book.images.len(),
            warnings: book.warnings.clone(),
        };
        // images -> Assets/
        for img in &book.images {
            let dest = self.dir.join("Assets").join(&img.name);
            if atomic_write(&dest, &img.bytes).is_err() {
                report.warnings.push(format!("图片 {} 写入 Assets 失败", img.name));
            }
        }
        // footnotes appended to last created chapter so they survive
        if !book.footnotes.is_empty() {
            if let Some(last) = created.last() {
                if let Some(sc) = self.scenes(&last.id).last() {
                    let mut body = self.read_scene_body(&sc.id, "zh");
                    for (label, text) in &book.footnotes {
                        body.push_str(&format!("\n\n[^{label}]: {text}"));
                    }
                    let _ = self.write_scene_body(&sc.id, "zh", &body);
                }
            }
        }
        // comments -> annotations on first scene of matching chapter
        for ann in &book.annotations {
            let target = created.iter()
                .find(|c| c.title == ann.chapter_title)
                .or_else(|| created.first());
            if let Some(ch) = target {
                if let Some(sc) = self.scenes(&ch.id).first() {
                    let body = self.read_scene_body(&sc.id, "zh");
                    if !body.is_empty() {
                        let end = body.char_indices().nth(1)
                            .map(|(i, _)| i).unwrap_or(body.len());
                        let note = if ann.author.is_empty() {
                            ann.note.clone()
                        } else {
                            format!("{}（{}）", ann.note, ann.author)
                        };
                        let _ = self.add_annotation(&sc.id, "zh", 0, end, &note);
                    }
                }
            }
        }
        self.log_activity(&format!("导入文档：{}", report.summary()));
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn search_export_import() {
        let root = temp_root("search");
        let mut p = Project::create(&root, "搜索测试", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "s").unwrap();
        p.write_scene_body(&sc.id, "zh", "灯塔的光一明一灭，雾里有人。")
            .unwrap();
        assert_eq!(p.search("灯塔").len(), 1);
        assert_eq!(p.search("不存在的词").len(), 0);
        let out = p.export_book("md").unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.contains("灯塔的光"));

        let import = root.join("import.md");
        std::fs::write(
            &import,
            "# 导入章\n\n## 场景A\n\n正文A\n\n## 场景B\n\n正文B\n",
        )
        .unwrap();
        let ch2 = p.import_markdown(&import).unwrap();
        assert_eq!(ch2.title, "导入章");
        assert_eq!(p.scenes(&ch2.id).len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn export_preview_and_image_resolution() {
        let root = temp_root("preview");
        let mut p = Project::create(&root, "雾港来信", "简介", "中文", 0).unwrap();
        // A real 1x1 PNG in Assets/, referenced from the body, plus a
        // missing reference that must stay as literal text.
        let png: Vec<u8> = {
            let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
            v.extend_from_slice(&[0, 0, 0, 13]);
            v.extend_from_slice(b"IHDR");
            v.extend_from_slice(&1u32.to_be_bytes());
            v.extend_from_slice(&1u32.to_be_bytes());
            v.extend_from_slice(&[8, 2, 0, 0, 0]);
            v.extend_from_slice(&[0, 0, 0, 0]);
            v
        };
        std::fs::write(p.dir.join("Assets/harbor.png"), &png).unwrap();
        std::fs::write(p.dir.join("Assets/cover.png"), &png).unwrap();
        let ch = p.add_chapter("雾港").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        p.write_scene_body(
            &sc.id,
            "zh",
            "雾漫过来。\n\n![雾港全景](harbor.png)\n\n![缺失图](nope.png) 这一行保留原文。",
        )
        .unwrap();
        let doc = p.assemble_book();
        assert!(doc.cover_image.is_some(), "Assets/cover.png picked up");
        let blocks = &doc.chapters[0].blocks;
        assert!(matches!(blocks[1], Block::Image(_)), "{blocks:?}");
        assert!(matches!(&blocks[2], Block::Para(t) if t.contains("nope.png")));

        let preview = p.export_preview(&ExportTemplate::Submission.default_options());
        assert_eq!(preview.chapter_count, 1);
        assert_eq!(preview.scene_count, 1);
        assert_eq!(preview.image_count, 2); // cover + inline
        assert!(preview.total_words > 0 && preview.estimated_pages >= 3);
        assert_eq!(preview.chapters[0].0, "第1章 雾港");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn docx_odt_import_as_chapters_and_project_roundtrip() {
        let root = temp_root("import-rt");
        let mut p = Project::create(&root, "雾港来信", "一封迟到的信。", "中文", 0).unwrap();
        for (title, body) in [
            ("雾港", "雾从海面上漫过来。\n\n灯塔的光一明一灭。"),
            ("灯塔", "老陈说，雾里有人喊他的名字。"),
        ] {
            let ch = p.add_chapter(title).unwrap();
            let sc = p.add_scene(&ch.id, "场景 1").unwrap();
            p.write_scene_body(&sc.id, "zh", body).unwrap();
        }
        for (ext, path) in [
            ("docx", p.export_docx().unwrap()),
            ("odt", p.export_odt().unwrap()),
        ] {
            // As new chapters of a fresh project.
            let root2 = temp_root(&format!("import-rt-{ext}"));
            let mut q = Project::create(&root2, "接收项目", "", "中文", 0).unwrap();
            let created = q.import_document_as_chapters(&path).unwrap();
            // 前言 (cover description) + 2 chapters.
            assert_eq!(created.len(), 3, "{ext}: {:?}", created.iter().map(|c| &c.title).collect::<Vec<_>>());
            assert_eq!(created[1].title, "雾港");
            assert_eq!(created[2].title, "灯塔");
            let scenes = q.scenes(&created[1].id);
            let body = q.read_scene_body(&scenes[0].id, "zh");
            assert!(body.contains("雾从海面上漫过来。"), "{ext}: {body}");
            assert!(body.contains("灯塔的光一明一灭。"));
            let _ = std::fs::remove_dir_all(&root2);

            // As a brand-new project: title/description/chapters intact.
            let root3 = temp_root(&format!("import-proj-{ext}"));
            let info = import_document_as_project(&root3, &path).unwrap();
            assert_eq!(info.meta.name, "雾港来信");
            assert!(info.meta.description.contains("一封迟到的信"));
            let reopened = Project::open(&info.dir).unwrap();
            assert_eq!(reopened.chapters().len(), 2);
            assert_eq!(reopened.chapters()[0].title, "雾港");
            let _ = std::fs::remove_dir_all(&root3);
        }
        let _ = std::fs::remove_dir_all(&root);
    }


    /// Write sample exports (all templates x DOCX/ODT/PDF, with cover
    /// + inline PNG) to /tmp/ns-export-check for external validation
    /// with pdffonts/pdftotext/LibreOffice. Ignored by default:
    /// `cargo test export_sample_for_external_check -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn export_sample_for_external_check() {
        let out_dir = PathBuf::from("/tmp/ns-export-check");
        let _ = std::fs::remove_dir_all(&out_dir);
        std::fs::create_dir_all(&out_dir).unwrap();
        let root = temp_root("sample");
        let mut p = Project::create(&root, "雾港来信", "一封迟到了十年的信，牵出雾港的秘密。", "中文", 0).unwrap();
        // Valid 400x300 RGB PNG (gradient), built with our own zlib+crc.
        let png = {
            fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
                let mut out = (data.len() as u32).to_be_bytes().to_vec();
                out.extend_from_slice(kind);
                out.extend_from_slice(data);
                let mut crc_data = kind.to_vec();
                crc_data.extend_from_slice(data);
                out.extend_from_slice(&crate::export::zip::crc32(&crc_data).to_be_bytes());
                out
            }
            let (w, h) = (400u32, 300u32);
            let mut raw = Vec::new();
            for y in 0..h {
                raw.push(0u8);
                for x in 0..w {
                    raw.extend_from_slice(&[
                        ((x / 50) * 32) as u8,
                        ((y / 50) * 40) as u8,
                        160,
                    ]);
                }
            }
            let mut ihdr = Vec::new();
            ihdr.extend_from_slice(&w.to_be_bytes());
            ihdr.extend_from_slice(&h.to_be_bytes());
            ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
            let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
            png.extend(chunk(b"IHDR", &ihdr));
            png.extend(chunk(b"IDAT", &crate::export::zip::zlib_compress(&raw)));
            png.extend(chunk(b"IEND", &[]));
            png
        };
        std::fs::write(p.dir.join("Assets/cover.png"), &png).unwrap();
        std::fs::write(p.dir.join("Assets/harbor.png"), &png).unwrap();
        let bodies = [
            ("雾港", "雾从海面上漫过来的时候，林晚舟正站在防波堤的尽头。她数了数口袋里的船票，一共三张，多出来的一张是谁的？\n\n![雾港全景](harbor.png)\n\n远处，灯塔的光一明一灭，像谁在雾里眨眼睛。她把信封捏得发皱，邮戳上的日期是十年前。"),
            ("灯塔", "灯塔守夜人老陈说，雾里有人喊他的名字，声音和年轻时一模一样。他把茶杯搁在窗台上，听见远处汽笛拖长的尾音。\n\n沈雾把航海日志翻到最后一页，墨迹被海水洇开，只剩下半句未写完的话：潮汐退去的时候，岛就会"),
            ("归途", "雨下了一整夜，石板路被洗得发亮。林晚舟终于明白，那封信不是写给她的，而是写给十年后的雾港。\n\n她把船票放回口袋，转身走向邮局的绿漆门。有些答案，要等雾散了才看得清。"),
        ];
        for (title, body) in bodies {
            let ch = p.add_chapter(title).unwrap();
            let sc = p.add_scene(&ch.id, "场景 1").unwrap();
            // Repeat body so chapters span multiple pages.
            p.write_scene_body(&sc.id, "zh", &format!("{body}\n\n{}", body.repeat(6))).unwrap();
        }
        for template in [ExportTemplate::Submission, ExportTemplate::Print, ExportTemplate::Minimal] {
            let opts = template.default_options();
            for path in [
                p.export_docx_with_options(&opts).unwrap(),
                p.export_odt_with_options(&opts).unwrap(),
                p.export_pdf_with_options(&opts).unwrap(),
            ] {
                let dest = out_dir.join(path.file_name().unwrap());
                std::fs::copy(&path, &dest).unwrap();
                println!("sample: {} ({} bytes)", dest.display(), std::fs::metadata(&dest).unwrap().len());
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Long-form benchmark: ~500k CJK characters across 100 chapters.
    /// Ignored by default (creates a big synthetic project); run with
    /// `cargo test export_benchmark_500k -- --ignored --nocapture`.
    /// Numbers are recorded in docs/EXPORT.md.
    #[test]
    #[ignore]
    fn export_benchmark_500k() {
        let root = temp_root("bench500k");
        let mut p = Project::create(&root, "长篇基准", "五十万字合成项目", "中文", 500_000).unwrap();
        // Combinatorially generated text (deterministic LCG over
        // subject/place/action fragments) so deflate ratios and the
        // font-subset glyph count are not degenerate repetitions.
        let subjects = ["林晚舟", "老陈", "沈雾", "邮差阿伯", "守塔人", "渔船老大", "茶馆老板娘", "测绘员小周", "外婆", "船长"];
        let places = ["防波堤", "灯塔下", "旧邮局", "石板路口", "渔港码头", "海图室", "茶馆二楼", "潮汐观测站", "废弃船坞", "雾港车站"];
        let actions = [
            "把信封捏得发皱，望着海面上慢慢散开的雾，半天没有说话",
            "数了数口袋里的船票，忽然想起十年前那个没有等到的人",
            "把航海日志翻到最后一页，墨迹被海水洇开，只剩半句",
            "听见远处汽笛拖长的尾音，像谁在雾里喊他的名字",
            "在旧地图上用铅笔画了一个圈，圈里是沉船的位置",
            "望着灯塔的光一明一灭，心里盘算着明天的潮汐",
            "把茶杯搁在窗台上，雨声敲打着玻璃，一阵紧似一阵",
            "沿着石板路慢慢走，鞋底沾满了海边的细沙和盐粒",
            "打开铁皮盒子，里面是发黄的照片和一枚生锈的钥匙",
            "站在礁石上数浪头，数到第七个的时候，天边亮了",
        ];
        let mut seed: u64 = 0x9E3779B97F4A7C15;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut total = 0usize;
        for c in 0..100 {
            let ch = p.add_chapter(&format!("雾港第{}夜", c + 1)).unwrap();
            let sc = p.add_scene(&ch.id, "场景 1").unwrap();
            let mut body = String::with_capacity(16_384);
            while body.chars().count() < 5_000 {
                let mut para = String::new();
                for _ in 0..6 {
                    let a = subjects[(next() % 10) as usize];
                    let b = places[(next() % 10) as usize];
                    let d = actions[(next() % 10) as usize];
                    para.push_str(&format!("{a}站在{b}，{d}。"));
                }
                total += para.chars().count();
                body.push_str(&para);
                body.push_str("\n\n");
            }
            p.write_scene_body(&sc.id, "zh", &body).unwrap();
        }
        assert!(total >= 500_000, "benchmark book too small: {total}");
        println!("synthetic project: {total} chars, 100 chapters");
        let opts = ExportTemplate::Submission.default_options();
        for (label, run) in [
            ("md", 0), ("docx", 1), ("odt", 2), ("pdf", 3),
        ] {
            let t = std::time::Instant::now();
            let path = match run {
                0 => p.export_book("md").unwrap(),
                1 => p.export_docx_with_options(&opts).unwrap(),
                2 => p.export_odt_with_options(&opts).unwrap(),
                _ => p.export_pdf_with_options(&opts).unwrap(),
            };
            let size = std::fs::metadata(&path).unwrap().len();
            println!("{label}: {:?}  {} bytes  {}", t.elapsed(), size, path.display());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
    fn compile_sample(root: &PathBuf) -> Project {
        let mut p = Project::create(root, "雾港来信", "一封迟到的信。", "中文", 0).unwrap();
        for (title, scene, status, zh, en) in [
            ("雾港", "抵达", "Final",
             "雾从海面上漫过来，Hello 世界。\n\n> 雾里有人。\n\n[^1]: 雾港为虚构地名。",
             "The fog came in from the sea."),
            ("灯塔", "守夜", "Draft",
             "老陈说，雾里有人喊他的名字。\n\n![缺失图](nope.png)",
             ""),
        ] {
            let ch = p.add_chapter(title).unwrap();
            let sc = p.add_scene(&ch.id, scene).unwrap();
            let mut meta = p.entity_meta("scene", &sc.id);
            meta.status = status.into();
            meta.label = "送审".into();
            p.save_entity_meta(&meta).unwrap();
            p.write_scene_body(&sc.id, "zh", zh).unwrap();
            if !en.is_empty() { p.write_scene_body(&sc.id, "en", en).unwrap(); }
        }
        p
    }

    #[test]
    fn compile_batch_manifest_snapshot_filter_and_consistency() {
        let root = temp_root("compile-batch");
        let mut p = compile_sample(&root);
        // preset save (project) + restart-equivalent reload
        let mut preset = CompilePreset::default();
        preset.name = "某出版社 A5 投稿模板".into();
        preset.author = "林晚舟".into();
        preset.formats = vec!["pdf".into(), "docx".into(), "odt".into(),
                              "epub".into(), "rtf".into(), "html".into(),
                              "fountain".into()];
        preset.show_scene_titles = true;
        preset.toc_depth = 2;
        p.save_compile_preset(&preset, None).unwrap();
        let (presets, errs) = p.list_compile_presets(&root);
        assert!(errs.is_empty(), "{errs:?}");
        assert!(presets.iter().any(|x| x.name == "某出版社 A5 投稿模板"
            && x.scope == "project"));
        // global preset
        let mut g = preset.clone(); g.name = "全局电子书".into();
        p.save_compile_preset(&g, Some(&root)).unwrap();
        assert!(p.list_compile_presets(&root).0.iter()
            .any(|x| x.name == "全局电子书" && x.scope == "global"));

        let base = ExportOptions::base();
        let outcome = p.compile(&preset, &base, true, &CancelToken::new(),
                                &mut |_| {}).unwrap();
        assert_eq!(outcome.files.len(), 7);
        assert!(outcome.snapshot_path.as_ref().unwrap().is_file());
        // preflight: untranslated not required (zh), missing image + unsaved
        assert!(outcome.preflight.issues.iter().any(|i| i.kind == "missing-image"));
        assert!(outcome.preflight.issues.iter().any(|i| i.kind == "unsaved"));
        // manifest
        let manifest_text = std::fs::read_to_string(
            outcome.manifest_path.as_ref().unwrap()).unwrap();
        let manifest: ExportManifest = serde_json::from_str(&manifest_text).unwrap();
        assert_eq!(manifest.entries.len(), 7);
        assert!(manifest.entries.iter().all(|e| e.preset_name == preset.name
            && e.chapter_titles.len() == 2 && e.word_count > 0));
        assert!(manifest.entries.iter().any(|e| e.font_embedding.contains("OFL")));
        // chapter/TOC consistency across formats
        for path in &outcome.files {
            let bytes = std::fs::read(path).unwrap();
            let ext = path.extension().unwrap().to_string_lossy().into_owned();
            match ext.as_str() {
                "docx" => {
                    let book = crate::export::import::parse_docx(&bytes, "x").unwrap();
                    assert_eq!(book.chapters.len(), 2);
                    assert_eq!(book.chapters[0].title, "雾港");
                    assert!(!book.footnotes.is_empty(), "docx footnotes part");
                }
                "odt" => {
                    let book = crate::export::import::parse_odt(&bytes, "x").unwrap();
                    assert_eq!(book.chapters.len(), 2);
                }
                "epub" => {
                    assert!(formats::validate_epub(&bytes).is_ok());
                    let book = formats::parse_epub(&bytes, "x").unwrap();
                    assert_eq!(book.chapters.len(), 2);
                }
                "pdf" => {
                    let check = crate::export::pdf::verify_pdf(&bytes).unwrap();
                    assert!(check.has_embedded_font && check.has_tounicode);
                    let text = String::from_utf8_lossy(&bytes);
                    assert!(text.contains("/Annots"), "TOC internal links");
                    assert!(text.contains("/Outlines"), "bookmarks");
                }
                "html" => {
                    let text = String::from_utf8_lossy(&bytes);
                    assert!(text.contains("第1章 雾港") && text.contains("第2章 灯塔"));
                }
                _ => {}
            }
        }
        // status filter: only Final scene compiles
        let mut filtered = preset.clone();
        filtered.formats = vec!["md".into()];
        filtered.filter_statuses = vec!["Final".into()];
        filtered.safety_snapshot = false;
        let outcome = p.compile(&filtered, &base, false, &CancelToken::new(),
                                &mut |_| {}).unwrap();
        let md = std::fs::read_to_string(&outcome.files[0]).unwrap();
        assert!(md.contains("雾从海面上漫过来"));
        assert!(!md.contains("老陈说"), "Draft scene filtered out: {md}");
        // bilingual separate volumes + anonymous
        let mut sep = preset.clone();
        sep.formats = vec!["md".into()];
        sep.bilingual = "separate".into();
        sep.anonymous = true;
        sep.safety_snapshot = false;
        let outcome = p.compile(&sep, &base, false, &CancelToken::new(),
                                &mut |_| {}).unwrap();
        assert_eq!(outcome.files.len(), 2);
        for f in &outcome.files {
            assert!(!std::fs::read_to_string(f).unwrap().contains("林晚舟"),
                "anonymous leak in {}", f.display());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn compile_cancel_chunked_progress_500k_logic() {
        // 500k-char logic-layer evidence: assembly checks the cancel
        // token per scene and reports chunked progress; cancelling
        // mid-assembly errors and writes nothing.
        let root = temp_root("compile-cancel");
        let mut p = Project::create(&root, "长篇取消", "", "中文", 500_000).unwrap();
        let para = "雾港的雾还没有散，灯塔的光一明一灭，林晚舟站在防波堤上。".repeat(20);
        for c in 0..50 {
            let ch = p.add_chapter(&format!("第{}夜", c + 1)).unwrap();
            let sc = p.add_scene(&ch.id, "场景 1").unwrap();
            p.write_scene_body(&sc.id, "zh", &para.repeat(20)).unwrap();
        }
        let preset = CompilePreset::default();
        let opts = preset.resolve_options(&ExportOptions::base());
        let cancel = CancelToken::new();
        let cancel2 = cancel.clone();
        let mut progress_calls = 0usize;
        let result = p.assemble_book_compile(&preset, &opts, None, &cancel,
            &mut |prog| {
                progress_calls += 1;
                if prog.done >= 5 { cancel2.cancel(); }
            });
        assert!(result.is_err(), "cancelled assembly must error");
        assert!(progress_calls >= 5, "chunked progress reported");
        assert!(!p.dir.join("Exports").join("manifest.json").exists()
            || std::fs::read_dir(p.dir.join("Exports")).map(|mut d| d.next().is_none())
                .unwrap_or(true));
        // uncancelled assembly of the same book succeeds
        let (doc, scenes) = p.assemble_book_compile(
            &preset, &opts, None, &CancelToken::new(), &mut |_| {}).unwrap();
        assert_eq!(scenes.len(), 50);
        assert!(doc.total_chars() > 400_000, "{}", doc.total_chars());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn compile_detached_on_readonly_handle_background() {
        // v4.2.0: background compile runs on a read-only handle
        // (worker thread) while the GUI holds the write lock.
        let root = temp_root("compile-detached");
        let p = compile_sample(&root);
        let dir = p.dir.clone();
        let ro = Project::open_read_only(&dir).unwrap();
        let mut preset = CompilePreset::default();
        preset.formats = vec!["md".into(), "txt".into()];
        let base = ExportOptions::base();
        let mut progress_calls = 0usize;
        let outcome = ro.compile_detached(&preset, &base, false,
            &CancelToken::new(), &mut |_| progress_calls += 1).unwrap();
        assert_eq!(outcome.files.len(), 2);
        assert!(outcome.files.iter().all(|f| f.is_file()));
        assert!(outcome.manifest_path.as_ref().unwrap().is_file());
        assert!(outcome.snapshot_path.as_ref().unwrap().is_file(),
            "detached safety snapshot written");
        assert!(progress_calls > 0);
        // cancelled detached compile errors, writes no new manifest
        let cancel = CancelToken::new();
        cancel.cancel();
        assert!(ro.compile_detached(&preset, &base, false,
            &cancel, &mut |_| {}).is_err());
        drop(ro);
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn import_new_formats_preview_report_and_failure_unchanged() {
        let root = temp_root("import-formats");
        let mut p = compile_sample(&root);
        let mut preset = CompilePreset::default();
        preset.formats = vec!["epub".into(), "html".into(),
                              "fountain".into(), "rtf".into()];
        preset.safety_snapshot = false;
        let outcome = p.compile(&preset, &ExportOptions::base(), false,
                                &CancelToken::new(), &mut |_| {}).unwrap();
        for path in &outcome.files {
            let preview = Project::preview_import(path).unwrap();
            assert_eq!(preview.chapters.len(), 2,
                "{} preview: {}", path.display(), preview.preview_summary());
            let root2 = temp_root(&format!("import-recv-{}",
                path.extension().unwrap().to_string_lossy()));
            let mut q = Project::create(&root2, "接收", "", "中文", 0).unwrap();
            let before = q.chapters().len();
            let report = q.import_book_with_report(&preview).unwrap();
            assert!(report.chapters >= 2 && report.chars > 0, "{}", report.summary());
            assert!(q.chapters().len() > before);
            let _ = std::fs::remove_dir_all(&root2);
        }
        // failure leaves project unchanged
        let bad = root.join("bad.epub");
        std::fs::write(&bad, b"not an epub").unwrap();
        let chapters_before = p.chapters().len();
        assert!(p.import_document_as_chapters(&bad).is_err());
        assert_eq!(p.chapters().len(), chapters_before);
        // import as new project (epub) + bad file creates nothing
        let epub_path = outcome.files.iter()
            .find(|f| f.extension().map(|e| e == "epub").unwrap_or(false)).unwrap();
        let info = import_document_as_project(&root, epub_path).unwrap();
        assert_eq!(info.meta.name, "雾港来信");
        let dirs_before = std::fs::read_dir(&root).unwrap().count();
        assert!(import_document_as_project(&root, &bad).is_err());
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), dirs_before);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn docx_import_table_image_footnote_comment() {
        // Hand-built DOCX with table, image, footnote, comment.
        let document = "<?xml version=\"1.0\"?><w:document xmlns:w=\"urn:x\" \
            xmlns:r=\"urn:r\" xmlns:a=\"urn:a\" xmlns:wp=\"urn:wp\"><w:body>\
            <w:p><w:pPr><w:pStyle w:val=\"Title\"/></w:pPr><w:r><w:t>雾港来信</w:t></w:r></w:p>\
            <w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t>第1章 雾港</w:t></w:r></w:p>\
            <w:p><w:r><w:t>正文一段。</w:t></w:r></w:p>\
            <w:tbl><w:tr><w:tc><w:p><w:r><w:t>人物</w:t></w:r></w:p></w:tc>\
            <w:tc><w:p><w:r><w:t>身份</w:t></w:r></w:p></w:tc></w:tr>\
            <w:tr><w:tc><w:p><w:r><w:t>老陈</w:t></w:r></w:p></w:tc>\
            <w:tc><w:p><w:r><w:t>守夜人</w:t></w:r></w:p></w:tc></w:tr></w:tbl>\
            <w:p><w:r><w:drawing><wp:inline><wp:docPr id=\"1\" name=\"h.png\" descr=\"雾港全景\"/>\
            <a:graphic><a:graphicData><pic:pic xmlns:pic=\"urn:pic\"><pic:blipFill>\
            <a:blip r:embed=\"rId10\"/></pic:blipFill></pic:pic></a:graphicData></a:graphic>\
            </wp:inline></w:drawing></w:r></w:p>\
            </w:body></w:document>";
        let rels = "<?xml version=\"1.0\"?><Relationships xmlns=\"urn:rel\">\
            <Relationship Id=\"rId10\" Type=\"urn:image\" Target=\"media/image1.png\"/></Relationships>";
        let footnotes = "<?xml version=\"1.0\"?><w:footnotes xmlns:w=\"urn:x\">\
            <w:footnote w:id=\"2\"><w:p><w:r><w:t>雾港为虚构地名。</w:t></w:r></w:p></w:footnote></w:footnotes>";
        let comments = "<?xml version=\"1.0\"?><w:comments xmlns:w=\"urn:x\">\
            <w:comment w:id=\"0\" w:author=\"编辑\"><w:p><w:r><w:t>意象呼应第一章</w:t></w:r></w:p></w:comment></w:comments>";
        let bytes = crate::export::zip::zip_write(&[
            crate::export::zip::ZipEntry { name: "word/document.xml", data: document.as_bytes(), compress: true },
            crate::export::zip::ZipEntry { name: "word/_rels/document.xml.rels", data: rels.as_bytes(), compress: true },
            crate::export::zip::ZipEntry { name: "word/footnotes.xml", data: footnotes.as_bytes(), compress: true },
            crate::export::zip::ZipEntry { name: "word/comments.xml", data: comments.as_bytes(), compress: true },
            crate::export::zip::ZipEntry { name: "word/media/image1.png", data: b"\x89PNG", compress: false },
        ]);
        let book = crate::export::import::parse_docx(&bytes, "x").unwrap();
        assert_eq!(book.chapters.len(), 1);
        let paras = &book.chapters[0].scenes[0].paras;
        assert!(paras.iter().any(|p| p.contains("人物 | 身份")), "{paras:?}");
        assert!(paras.iter().any(|p| p.contains("老陈 | 守夜人")), "{paras:?}");
        assert!(paras.iter().any(|p| p.contains("雾港全景")), "{paras:?}");
        assert_eq!(book.images.len(), 1);
        assert_eq!(book.footnotes.len(), 1);
        assert_eq!(book.annotations.len(), 1);
        assert_eq!(book.annotations[0].author, "编辑");
        // import converts comment to annotation + image to Assets
        let root = temp_root("docx-enhanced");
        let mut p = Project::create(&root, "接收", "", "中文", 0).unwrap();
        let report = p.import_book_with_report(&book).unwrap();
        assert_eq!(report.annotations, 1);
        assert!(p.dir.join("Assets/image1.png").is_file());
        let ch = p.chapters().into_iter().find(|c| c.title == "雾港").unwrap();
        let sc = p.scenes(&ch.id).into_iter().next().unwrap();
        assert_eq!(p.annotations(&sc.id).len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn export_revision_and_ai_content_modes() {
        let root = temp_root("export-modes");
        let mut p = Project::create(&root, "模式", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        p.write_scene_body(&sc.id, "zh", "林晚舟望着灯塔。").unwrap();
        p.start_revision_round("", "#ff0000", true).unwrap();
        p.write_scene_body(&sc.id, "zh", "林晚舟望着雾港灯塔。").unwrap();
        p.close_revision_round().unwrap();
        // mark the added span as AI segment too
        let body = p.read_scene_body(&sc.id, "zh");
        let start = body.find("雾港").unwrap();
        p.record_ai_segment(&sc.id, "zh", start, start + 6, "雾港", "m").unwrap();
        let show = p.export_body_text(&sc.id, "zh", "show", "all");
        assert!(show.contains("【+"), "{show}");
        assert_eq!(p.export_body_text(&sc.id, "zh", "final", "all"), body);
        assert!(!p.export_body_text(&sc.id, "zh", "final", "exclude").contains("雾港"));
        assert_eq!(p.export_body_text(&sc.id, "zh", "final", "only"), "雾港");
        // compile preset carries the modes and accept flips status
        let mut preset = CompilePreset::default();
        preset.formats = vec!["md".into()];
        preset.revision_mode = "accept".into();
        preset.safety_snapshot = false;
        let preset = preset.validate().unwrap();
        assert_eq!(preset.resolve_options(&ExportOptions::base()).revision_mode, "accept");
        let outcome = p.compile(&preset, &ExportOptions::base(), false,
                                &CancelToken::new(), &mut |_| {}).unwrap();
        assert_eq!(outcome.files.len(), 1);
        assert!(p.revision_ops(None).iter().all(|o| o.status == "accepted"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
