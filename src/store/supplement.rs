//! v0.9.2 supplement round: R-04 Research/Scrapbook, R-09 Beat
//! Board/Story Map, R-10 structure reorganisation preview, R-24
//! graph/entity enhancement, R-32 snapshot version tree, R-34
//! Git/Restic completion helpers, R-36 onboarding/help.
//!
//! Red lines kept from earlier rounds: every write path goes
//! through [`Project::ensure_writable`]; new tables/columns arrive
//! via the backup-first migration in `structure.rs`; Markdown
//! bodies are never rewritten by organisation operations; AI never
//! edits the manuscript here; passwords never enter project files,
//! logs or argv (Restic/Git credentials stay with the system tools).

use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::{Context, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

// =====================================================================
// R-04 Research / Scrapbook
// =====================================================================

/// One Research item. `kind`: note / image / pdf / link / snapshot /
/// file. `path` is project-relative (copied under `Research/files/`)
/// for imported files; the original file is never modified.
/// `links` holds `character:<id>` / `world:<id>` / `scene:<id>`.
/// Research is excluded from compile/export unless
/// `compile_include` is explicitly switched on.
#[derive(Clone, Debug, Default)]
pub struct ResearchItem {
pub id: String,
pub kind: String,
pub title: String,
pub body: String,
pub path: String,
pub url: String,
pub tags: String,
pub summary: String,
pub links: Vec<String>,
pub compile_include: bool,
pub created_at: i64,
pub updated_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct ResearchBookmark {
pub id: String,
pub research_id: String,
pub page: i64,
pub label: String,
pub created_at: i64,
}

pub const RESEARCH_KINDS: [(&str, &str); 6] = [
("note", "Markdown 笔记"),
("image", "图片"),
("pdf", "PDF"),
("link", "网页链接"),
("snapshot", "网页快照"),
("file", "附件文件"),
];

impl Project {
pub fn research_items(&self) -> Vec<ResearchItem> {
let Ok(mut stmt) = self.conn.prepare(
"SELECT id,kind,title,body,path,url,tags,summary,links,compile_include,\
created_at,updated_at FROM research_items ORDER BY updated_at DESC, title",
) else { return Vec::new()};
let rows = stmt.query_map([], |r| {
let links: String = r.get(8)?;
Ok(ResearchItem {
id: r.get(0)?, kind: r.get(1)?, title: r.get(2)?, body: r.get(3)?,
path: r.get(4)?, url: r.get(5)?, tags: r.get(6)?, summary: r.get(7)?,
links: serde_json::from_str(&links).unwrap_or_default(),
compile_include: r.get::<_, i64>(9)?!= 0,
created_at: r.get(10)?, updated_at: r.get(11)?,
})
});
match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new()}
}

pub fn research_item(&self, id: &str) -> Option<ResearchItem> {
self.research_items().into_iter().find(|i| i.id == id)
}

pub fn save_research_item(&mut self, item: &mut ResearchItem) -> Result<()> {
self.ensure_writable("保存 Research 条目")?;
anyhow::ensure!(!item.title.trim().is_empty(), "Research 标题不能为空");
if item.id.is_empty() { item.id = new_id("res");}
if item.created_at == 0 { item.created_at = now_secs();}
item.updated_at = now_secs();
self.conn.execute(
"INSERT INTO research_items(id,kind,title,body,path,url,tags,summary,links,\
compile_include,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12) \
ON CONFLICT(id) DO UPDATE SET kind=?2,title=?3,body=?4,path=?5,url=?6,tags=?7,\
summary=?8,links=?9,compile_include=?10,updated_at=?12",
params![item.id, item.kind, item.title, item.body, item.path, item.url,
item.tags, item.summary,
serde_json::to_string(&item.links).unwrap_or_else(|_| "[]".into()),
i64::from(item.compile_include), item.created_at, item.updated_at],
)?;
self.touch();
Ok(())
}

pub fn add_research_note(&mut self, title: &str, body: &str) -> Result<ResearchItem> {
self.ensure_writable("新建 Research 笔记")?;
let mut item = ResearchItem {
kind: "note".into(), title: title.trim().to_string(),
body: body.to_string(),..Default::default()
};
self.save_research_item(&mut item)?;
// Mirror the note as a Markdown file under Research/ so it is
// visible outside the app and in the Binder file listing.
let rel = format!("{}.md", slugify(&item.title));
let _ = atomic_write(&self.dir.join("Research").join(&rel), body.as_bytes());
Ok(item)
}

/// Import a local file (Markdown / image / PDF / other) into
/// Research. The file is copied under `Research/files/`; the
/// original is only read. PDFs get a text-page extraction in
/// `body` (see [`pdf_extract_pages`]); images keep their path
/// for preview.
pub fn import_research_file(&mut self, src: &Path) -> Result<ResearchItem> {
self.ensure_writable("导入 Research 文件")?;
let bytes = std::fs::read(src)
.with_context(|| format!("读取导入文件失败: {}", src.display()))?;
let name = src.file_name().map(|n| n.to_string_lossy().into_owned())
.unwrap_or_else(|| "research-file".into());
let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase())
.unwrap_or_default();
let kind = match ext.as_str() {
"md" | "markdown" | "txt" => "note",
"png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => "image",
"pdf" => "pdf",
_ => "file",
};
let id = new_id("res");
let rel = format!("Research/files/{id}-{name}");
let dest = self.dir.join(&rel);
atomic_write(&dest, &bytes)?;
let body = match kind {
"note" => String::from_utf8_lossy(&bytes).into_owned(),
"pdf" => match pdf_extract_pages(&bytes) {
Ok(pages) => pages.iter().enumerate()
.map(|(i, p)| format!("--- 第 {} 页 ---\n{}", i + 1, p))
.collect::<Vec<_>>().join("\n\n"),
Err(e) => format!("（PDF 文本提取失败：{e}。原 PDF 已复制保存，可用外部阅读器打开 {}）", rel),
},
_ => String::new(),
};
let mut item = ResearchItem {
id, kind: kind.into(),
title: src.file_stem().map(|s| s.to_string_lossy().into_owned())
.unwrap_or_else(|| name.clone()),
body, path: rel,..Default::default()
};
self.save_research_item(&mut item)?;
Ok(item)
}

pub fn delete_research_item(&mut self, id: &str) -> Result<()> {
self.ensure_writable("删除 Research 条目")?;
if let Some(item) = self.research_item(id) {
let payload = serde_json::json!({
"id": item.id, "kind": item.kind, "title": item.title,
"body": item.body, "path": item.path, "url": item.url,
"tags": item.tags, "summary": item.summary, "links": item.links,
});
let _ = self.trash_insert("research_item", id, &item.title, payload);
}
self.conn.execute("DELETE FROM research_bookmarks WHERE research_id=?1", params![id])?;
self.conn.execute("DELETE FROM research_items WHERE id=?1", params![id])?;
self.touch();
Ok(())
}

/// Text pages of a PDF Research item (simplified text-page view;
/// layout/images of the PDF are not rendered — see README).
pub fn research_pdf_pages(&self, id: &str) -> Vec<String> {
let Some(item) = self.research_item(id) else { return Vec::new()};
if item.kind!= "pdf" { return Vec::new()}
let mut pages = Vec::new();
let mut cur = String::new();
for line in item.body.lines() {
if line.starts_with("--- 第 ") && line.ends_with(" 页 ---") {
if!cur.is_empty() ||!pages.is_empty() { pages.push(cur.trim().to_string());}
cur = String::new();
} else {
cur.push_str(line);
cur.push('\n');
}
}
if!cur.trim().is_empty() || pages.is_empty() { pages.push(cur.trim().to_string());}
pages
}

pub fn add_research_bookmark(&mut self, research_id: &str, page: i64, label: &str)
-> Result<ResearchBookmark> {
self.ensure_writable("添加 PDF 书签")?;
anyhow::ensure!(self.research_item(research_id).is_some(), "Research 条目不存在");
anyhow::ensure!(page >= 1, "页码从 1 开始");
let bm = ResearchBookmark {
id: new_id("rbm"), research_id: research_id.into(), page,
label: label.trim().to_string(), created_at: now_secs(),
};
self.conn.execute(
"INSERT INTO research_bookmarks(id,research_id,page,label,created_at) \
VALUES(?1,?2,?3,?4,?5)",
params![bm.id, bm.research_id, bm.page, bm.label, bm.created_at])?;
Ok(bm)
}

pub fn research_bookmarks(&self, research_id: &str) -> Vec<ResearchBookmark> {
let Ok(mut stmt) = self.conn.prepare(
"SELECT id,research_id,page,label,created_at FROM research_bookmarks \
WHERE research_id=?1 ORDER BY page, created_at") else { return Vec::new()};
let rows = stmt.query_map(params![research_id], |r| Ok(ResearchBookmark {
id: r.get(0)?, research_id: r.get(1)?, page: r.get(2)?,
label: r.get(3)?, created_at: r.get(4)?,
}));
match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new()}
}

pub fn delete_research_bookmark(&mut self, id: &str) -> Result<()> {
self.ensure_writable("删除 PDF 书签")?;
self.conn.execute("DELETE FROM research_bookmarks WHERE id=?1", params![id])?;
Ok(())
}

/// Save a PDF excerpt as a Markdown Research note, keeping the
/// source title and page number. The original PDF is untouched.
pub fn research_excerpt_to_note(&mut self, research_id: &str, page: i64, text: &str)
-> Result<ResearchItem> {
self.ensure_writable("保存 PDF 摘录")?;
let src = self.research_item(research_id)
.ok_or_else(|| anyhow::anyhow!("Research 条目不存在"))?;
anyhow::ensure!(!text.trim().is_empty(), "摘录文本不能为空");
let body = format!(
"> {}\n\n—— 摘自《{}》第 {} 页（Research PDF 摘录，原 PDF 未修改）\n",
text.trim().replace('\n', "\n> "), src.title, page);
let mut item = ResearchItem {
kind: "note".into(),
title: format!("摘录 · {} p.{}", src.title, page),
body, tags: "摘录".into(),
summary: format!("《{}》第 {} 页摘录", src.title, page),
links: src.links.clone(),..Default::default()
};
self.save_research_item(&mut item)?;
Ok(item)
}

/// Save a web page snapshot from already-fetched HTML: keeps the
/// HTML file, a Markdown conversion and the source URL.
pub fn save_web_snapshot(&mut self, url: &str, html: &str) -> Result<ResearchItem> {
self.ensure_writable("保存网页快照")?;
anyhow::ensure!(url.starts_with("http://") || url.starts_with("https://"),
"网页快照需要 http(s) URL");
let id = new_id("res");
let rel = format!("Research/files/{id}-snapshot.html");
atomic_write(&self.dir.join(&rel), html.as_bytes())?;
let md = html_to_markdown(html);
let title = html_title(html).unwrap_or_else(|| url.to_string());
let mut item = ResearchItem {
id, kind: "snapshot".into(), title,
body: format!("来源 URL：{url}\n\n{md}"),
path: rel, url: url.to_string(),..Default::default()
};
self.save_research_item(&mut item)?;
Ok(item)
}

/// Fetch a URL with the system `curl` and snapshot it. Failure is
/// reported honestly (no fabricated snapshot). Local-first: this
/// only runs on an explicit user action.
pub fn fetch_web_snapshot(&mut self, url: &str) -> Result<ResearchItem> {
self.ensure_writable("抓取网页快照")?;
anyhow::ensure!(url.starts_with("http://") || url.starts_with("https://"),
"网页快照需要 http(s) URL");
let out = std::process::Command::new("curl")
.args(["-fsSL", "--max-time", "25", "-A", "NovelStudio/1.0.0", url])
.output()
.map_err(|e| anyhow::anyhow!("无法运行系统 curl 抓取网页: {e}（可改用「保存链接」只存 URL）"))?;
if!out.status.success() {
let err = String::from_utf8_lossy(&out.stderr);
anyhow::bail!("网页抓取失败（未保存任何快照）: {}",
err.trim().lines().last().unwrap_or("未知错误"));
}
let html = String::from_utf8_lossy(&out.stdout).into_owned();
anyhow::ensure!(!html.trim().is_empty(), "网页抓取结果为空，未保存快照");
self.save_web_snapshot(url, &html)
}

pub fn add_research_link(&mut self, title: &str, url: &str) -> Result<ResearchItem> {
self.ensure_writable("添加网页链接")?;
anyhow::ensure!(url.starts_with("http://") || url.starts_with("https://"),
"链接需要 http(s) URL");
let mut item = ResearchItem {
kind: "link".into(),
title: if title.trim().is_empty() { url.to_string()} else { title.trim().into()},
url: url.to_string(),..Default::default()
};
self.save_research_item(&mut item)?;
Ok(item)
}

pub fn set_research_compile_include(&mut self, id: &str, include: bool) -> Result<()> {
self.ensure_writable("设置 Research 编译包含")?;
let n = self.conn.execute(
"UPDATE research_items SET compile_include=?1, updated_at=?2 WHERE id=?3",
params![i64::from(include), now_secs(), id])?;
anyhow::ensure!(n == 1, "Research 条目不存在");
Ok(())
}

/// Research items explicitly opted into compile/export.
pub fn research_compile_items(&self) -> Vec<ResearchItem> {
self.research_items().into_iter().filter(|i| i.compile_include).collect()
}

/// Documents for RAG context (lexical + embedding): title,
/// summary, tags and body of every Research item.
pub fn research_documents(&self) -> Vec<(String, String, String)> {
self.research_items().into_iter().map(|i| {
let text = format!("{} {} {} {}\n{}", i.title, i.summary, i.tags, i.url, i.body);
(i.id, format!("Research · {}", i.title), text)
}).collect()
}

/// Append an `@research/<title>` reference to a scene body
/// (explicit user action; the reference is plain Markdown text).
pub fn insert_research_ref(&mut self, scene_id: &str, lang: &str, research_id: &str)
-> Result<String> {
self.ensure_writable("插入 Research 引用")?;
let item = self.research_item(research_id)
.ok_or_else(|| anyhow::anyhow!("Research 条目不存在"))?;
let reference = research_ref_text(&item);
let body = self.read_scene_body(scene_id, lang);
let sep = if body.is_empty() || body.ends_with('\n') { ""} else { "\n"};
self.write_scene_body(scene_id, lang, &format!("{body}{sep}{reference}\n"))?;
Ok(reference)
}

/// `@research/...` references in scene bodies that match no
/// Research item (report-only).
pub fn unresolved_research_refs(&self) -> Vec<(String, String)> {
let titles: HashSet<String> = self.research_items().iter()
.flat_map(|i| [i.title.clone(), i.id.clone()]).collect();
let mut out = Vec::new();
for sc in self.all_scenes() {
for lang in ["zh", "en"] {
for r in parse_research_refs(&self.read_scene_body(&sc.id, lang)) {
if!titles.contains(&r) {
out.push((sc.title.clone(), r));
}
}
}
}
out.sort();
out.dedup();
out
}
}

pub fn research_ref_text(item: &ResearchItem) -> String {
    // Titles with whitespace/punctuation would truncate the
    // reference token, so fall back to the stable id.
    if item.title.chars().any(|c| c.is_whitespace()
        || "，。、；：！？,.!?;:「」『』（）()【】\"/".contains(c)) {
        format!("@research/{}", item.id)
    } else {
        format!("@research/{}", item.title)
    }
}

/// Parse `@research/<title-or-id>` references from a body. A
/// reference runs to whitespace or common punctuation.
pub fn parse_research_refs(body: &str) -> Vec<String> {
let mut out = Vec::new();
let mut rest = body;
while let Some(pos) = rest.find("@research/") {
let after = &rest[pos + "@research/".len()..];
let name: String = after.chars()
.take_while(|c|!c.is_whitespace()
&&!"，。、；：！？,.!?;:「」『』（）()\"'".contains(*c))
.take(64).collect();
if!name.is_empty() { out.push(name);}
rest = after;
}
out
}

// =====================================================================
// v2.2.0 material canvas + journey review (docs/V2.2.0-工程指导.md)
// =====================================================================

impl Project {
    /// Material cards over all Research items (view model only).
    pub fn material_cards(&self) -> Vec<crate::canvas::MaterialCard> {
        self.research_items().into_iter().map(|i| crate::canvas::MaterialCard {
            excerpt: crate::canvas::card_excerpt(&i.summary, &i.body, 120),
            source: crate::canvas::card_source(&i.kind, &i.url, &i.path),
            tags: crate::canvas::parse_tags(&i.tags),
            id: i.id, kind: i.kind, title: i.title, links: i.links,
            compile_include: i.compile_include, updated_at: i.updated_at,
        }).collect()
    }

    /// v4.1.0 whole-project canvas nodes (view model only):
    /// scenes/characters/world/beats/events/materials in one list.
    pub fn project_nodes(&self) -> Vec<crate::canvas::ProjectNode> {
        use crate::canvas::{card_excerpt, ProjectNode};
        let mut out = Vec::new();
        let chapters: HashMap<String, String> = self.chapters().into_iter()
            .map(|c| (c.id, c.title)).collect();
        let char_names: Vec<String> = self.characters().into_iter()
            .map(|c| c.name).collect();
        for sc in self.all_scenes() {
            let body = self.read_scene_body(&sc.id, "zh");
            let present: Vec<&str> = char_names.iter().map(String::as_str)
                .filter(|n| !n.is_empty() && body.contains(n)).collect();
            out.push(ProjectNode {
                key: format!("scene:{}", sc.id), kind: "scene".into(),
                id: sc.id.clone(), title: sc.title.clone(),
                excerpt: card_excerpt("", &body, 100),
                refs: format!("{}{}", chapters.get(&sc.chapter_id)
                    .cloned().unwrap_or_default(),
                    if present.is_empty() { String::new() }
                    else { format!(" · 出场：{}", present.join("、")) }),
            });
        }
        for c in self.characters() {
            out.push(ProjectNode {
                key: format!("character:{}", c.id), kind: "character".into(),
                id: c.id.clone(), title: c.name.clone(),
                excerpt: card_excerpt("", &format!("{} {} {}", c.identity,
                    c.personality, c.background), 100),
                refs: c.relationships.chars().take(60).collect(),
            });
        }
        for w in self.world_entries() {
            out.push(ProjectNode {
                key: format!("world:{}", w.id), kind: "world".into(),
                id: w.id.clone(), title: w.title.clone(),
                excerpt: card_excerpt("", &w.body, 100),
                refs: format!("{} · {}", w.category, w.status),
            });
        }
        for b in self.beats() {
            out.push(ProjectNode {
                key: format!("beat:{}", b.id), kind: "beat".into(),
                id: b.id.clone(), title: b.title.clone(),
                excerpt: card_excerpt("", &b.body, 100),
                refs: format!("{} {}", b.act, b.group_name).trim().to_string(),
            });
        }
        for e in self.timeline_events() {
            out.push(ProjectNode {
                key: format!("event:{}", e.id), kind: "event".into(),
                id: e.id.clone(), title: e.title.clone(),
                excerpt: card_excerpt("", &e.description, 100),
                refs: format!("{} · {} · {}", e.story_time, e.characters,
                    e.location),
            });
        }
        for i in self.research_items() {
            if crate::canvas::parse_tags(&i.tags).iter()
                .any(|t| t == crate::canvas::INBOX_TAG) { continue; }
            out.push(ProjectNode {
                key: format!("material:{}", i.id), kind: "material".into(),
                id: i.id.clone(), title: i.title.clone(),
                excerpt: card_excerpt(&i.summary, &i.body, 100),
                refs: i.tags.clone(),
            });
        }
        out
    }

    /// v4.1.0 desk inbox: unfiled captures (Research notes tagged
    /// 案头收件). Zero schema change; read-only guard on writes.
    pub fn inbox_items(&self) -> Vec<ResearchItem> {
        self.research_items().into_iter().filter(|i|
            crate::canvas::parse_tags(&i.tags).iter()
                .any(|t| t == crate::canvas::INBOX_TAG)).collect()
    }

    pub fn inbox_capture(&mut self, title: &str, body: &str)
        -> Result<ResearchItem> {
        self.ensure_writable("案头收件")?;
        anyhow::ensure!(!body.trim().is_empty() || !title.trim().is_empty(),
            "收件内容不能为空");
        let mut item = ResearchItem {
            kind: "note".into(),
            title: crate::canvas::inbox_title(title, body),
            body: body.to_string(), tags: crate::canvas::INBOX_TAG.into(),
            ..Default::default()
        };
        self.save_research_item(&mut item)?;
        Ok(item)
    }

    /// File an inbox capture into its confirmed home. The capture
    /// is deleted afterwards (into the recycle bin, recoverable).
    /// Returns a human summary. Nothing is written before the
    /// caller confirms the target.
    pub fn inbox_file(&mut self, id: &str, target: &str) -> Result<String> {
        self.ensure_writable("案头归位")?;
        let item = self.research_item(id)
            .ok_or_else(|| anyhow::anyhow!("收件条目不存在"))?;
        let summary = match target {
            "character" => {
                let mut c = Character { name: item.title.clone(),
                    background: item.body.clone(), ..Default::default() };
                self.save_character(&mut c)?;
                format!("已归位为人物档案《{}》", c.name)
            }
            "world" => {
                let mut e = WorldEntry { category: "案头归位".into(),
                    title: item.title.clone(), body: item.body.clone(),
                    status: "Draft".into(), ..Default::default() };
                self.save_world_entry(&mut e)?;
                format!("已归位为世界观条目《{}》", e.title)
            }
            "scene" => {
                let chapter = match self.chapters().into_iter().next() {
                    Some(ch) => ch,
                    None => self.add_chapter("案头归位")?,
                };
                let sc = self.add_scene(&chapter.id, &item.title)?;
                self.write_scene_body(&sc.id, "zh", &item.body)?;
                format!("已归位为新场景《{}》（{}）", sc.title, chapter.title)
            }
            "beat" => {
                let mut b = Beat { title: item.title.clone(),
                    body: item.body.clone(), ..Default::default() };
                self.save_beat(&mut b)?;
                format!("已归位为情节 Beat《{}》", b.title)
            }
            _ => {
                let mut kept = item.clone();
                kept.tags = crate::canvas::parse_tags(&kept.tags).into_iter()
                    .filter(|t| t != crate::canvas::INBOX_TAG)
                    .collect::<Vec<_>>().join(",");
                self.save_research_item(&mut kept)?;
                return Ok(format!("已保留为素材《{}》", kept.title));
            }
        };
        self.delete_research_item(id)?;
        Ok(summary)
    }

    /// Highlight-to-card: selected text from any Research item
    /// becomes a new excerpt card with attribution; source untouched.
    pub fn highlight_to_card(&mut self, research_id: &str, page: Option<i64>,
                             text: &str) -> Result<ResearchItem> {
        self.ensure_writable("高亮成卡")?;
        let src = self.research_item(research_id)
            .ok_or_else(|| anyhow::anyhow!("Research 条目不存在"))?;
        anyhow::ensure!(!text.trim().is_empty(), "高亮文本不能为空");
        let (title, body, tags, summary) = crate::canvas::highlight_card_fields(
            &src.title, &src.url, page, text,
            &crate::canvas::parse_tags(&src.tags));
        let mut item = ResearchItem {
            kind: "note".into(), title, body, tags, summary,
            links: src.links.clone(), ..Default::default()
        };
        self.save_research_item(&mut item)?;
        Ok(item)
    }

    /// Toggle a bidirectional link on a material card.
    pub fn toggle_research_link(&mut self, research_id: &str, link: &str)
        -> Result<Vec<String>> {
        self.ensure_writable("关联素材卡")?;
        anyhow::ensure!(
            ["character:", "world:", "scene:"].iter().any(|p| link.starts_with(p)),
            "链接须为 character:/world:/scene: 前缀");
        let mut item = self.research_item(research_id)
            .ok_or_else(|| anyhow::anyhow!("Research 条目不存在"))?;
        item.links = crate::canvas::toggle_link(&item.links, link);
        let links = item.links.clone();
        self.save_research_item(&mut item)?;
        Ok(links)
    }

    /// Journey-review events (read-only): structure, snapshots,
    /// milestones and the 90-day word history.
    pub fn journey_events(&self) -> Vec<crate::canvas::JourneyEvent> {
        use crate::canvas::{JourneyEvent, JourneyLane};
        let mut out = Vec::new();
        let chapters = self.chapters();
        let chapter_title: HashMap<String, String> = chapters.iter()
            .map(|c| (c.id.clone(), c.title.clone())).collect();
        for sc in self.all_scenes() {
            out.push(JourneyEvent {
                lane: JourneyLane::Structure, at: sc.updated_at,
                title: sc.title.clone(),
                detail: format!("{} · {}", chapter_title.get(&sc.chapter_id)
                    .cloned().unwrap_or_default(), sc.status),
                target_kind: "scene".into(), target_id: sc.id,
            });
        }
        for v in self.version_tree(None) {
            out.push(JourneyEvent {
                lane: JourneyLane::Snapshot, at: v.created_at,
                title: if v.name.is_empty() { v.scene_title.clone() } else { v.name.clone() },
                detail: format!("{} · {} · {} 字（{:+}）", v.scene_title, v.trigger,
                                v.words, v.word_delta),
                target_kind: "snapshot".into(), target_id: v.version_id,
            });
        }
        for m in self.milestones() {
            out.push(JourneyEvent {
                lane: JourneyLane::Milestone, at: m.created_at,
                title: m.name.clone(),
                detail: format!("{} · {} 个场景版本", m.scope, m.items),
                target_kind: String::new(), target_id: String::new(),
            });
        }
        let days: Vec<(String, i64)> = self.writing_history(90).into_iter()
            .filter(|d| d.has_exact || d.has_approx)
            .map(|d| (d.date, if d.has_exact { d.exact_words }
                      else { d.approx_words as i64 })).collect();
        let cumulative = crate::canvas::cumulative_words(&days);
        for ((date, delta), (_, total)) in days.iter().zip(cumulative.iter()) {
            let at = crate::store::util::parse_date_start(date).unwrap_or(0);
            out.push(JourneyEvent {
                lane: JourneyLane::Words, at,
                title: date.clone(),
                detail: format!("当日 {delta:+} 字 · 累计 {total} 字"),
                target_kind: String::new(), target_id: String::new(),
            });
        }
        out.sort_by_key(|e| e.at);
        out
    }
}

/// Minimal pure-Rust PDF text extraction (no new dependency):
/// inflates FlateDecode streams with flate2 and reads Tj/TJ text
/// showing operators page by page. This is a text-page view — PDF
/// layout, fonts and images are not rendered (honest simplification,
/// see README). Encrypted or object-stream-only PDFs error clearly.
pub fn pdf_extract_pages(bytes: &[u8]) -> Result<Vec<String>> {
anyhow::ensure!(bytes.starts_with(b"%PDF"), "不是 PDF 文件（缺少 %PDF 头）");
let text = String::from_utf8_lossy(bytes);
anyhow::ensure!(!text.contains("/Encrypt"),
"PDF 已加密，无法提取文本（原文件未修改，可用外部阅读器打开）");
let mut pages: Vec<String> = Vec::new();
let mut search_from = 0usize;
while let Some(rel) = find_subslice(&bytes[search_from..], b"stream") {
let start = search_from + rel + b"stream".len();
let start = skip_eol(bytes, start);
let Some(rel_end) = find_subslice(&bytes[start..], b"endstream") else { break};
let raw = &bytes[start..start + rel_end];
let raw = trim_eol_end(raw);
let decoded = inflate_pdf_stream(raw).unwrap_or_else(|| raw.to_vec());
let content = String::from_utf8_lossy(&decoded);
if content.contains("BT") && (content.contains("Tj") || content.contains("TJ")) {
let page = pdf_content_text(&content);
pages.push(page);
}
search_from = start + rel_end + b"endstream".len();
}
anyhow::ensure!(!pages.is_empty(),
"未能从 PDF 提取到文本（可能是扫描图片 PDF 或对象流压缩格式；原文件未修改）");
Ok(pages)
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
hay.windows(needle.len()).position(|w| w == needle)
}
fn skip_eol(bytes: &[u8], mut i: usize) -> usize {
if bytes.get(i) == Some(&b'\r') { i += 1;}
if bytes.get(i) == Some(&b'\n') { i += 1;}
i
}
fn trim_eol_end(mut raw: &[u8]) -> &[u8] {
while matches!(raw.last(), Some(b'\n') | Some(b'\r')) { raw = &raw[..raw.len() - 1];}
raw
}
fn inflate_pdf_stream(raw: &[u8]) -> Option<Vec<u8>> {
use std::io::Read;
let mut out = Vec::new();
if flate2::read::ZlibDecoder::new(raw).read_to_end(&mut out).is_ok() &&!out.is_empty() {
return Some(out);
}
out.clear();
if flate2::read::DeflateDecoder::new(raw).read_to_end(&mut out).is_ok() &&!out.is_empty() {
return Some(out);
}
None
}

/// Extract shown text from one PDF content stream.
fn pdf_content_text(content: &str) -> String {
let mut out = String::new();
let bytes = content.as_bytes();
let mut i = 0usize;
while i < bytes.len() {
match bytes[i] {
b'(' => {
let (s, next) = pdf_literal_string(content, i);
// Only keep strings that are shown (followed by Tj/TJ/'/").
let tail = content[next..].trim_start();
if tail.starts_with("Tj") || tail.starts_with('\'')
|| tail.starts_with('"') || tail.starts_with(']')
|| tail.starts_with('-') || tail.chars().next()
.map(|c| c.is_ascii_digit()).unwrap_or(false) {
out.push_str(&s);
}
i = next;
}
b'<' if bytes.get(i + 1)!= Some(&b'<') => {
if let Some(end) = content[i..].find('>') {
let hex: String = content[i + 1..i + end].chars()
.filter(|c| c.is_ascii_hexdigit()).collect();
let tail = content[i + end + 1..].trim_start();
if tail.starts_with("Tj") || tail.starts_with(']') {
out.push_str(&decode_pdf_hex(&hex));
}
i += end + 1;
} else { i += 1;}
}
b'T' if content[i..].starts_with("Td") || content[i..].starts_with("TD")
|| content[i..].starts_with("T*") => {
if!out.ends_with('\n') &&!out.is_empty() { out.push('\n');}
i += 2;
}
_ => i += 1,
}
}
out.trim().to_string()
}

fn pdf_literal_string(content: &str, start: usize) -> (String, usize) {
let bytes = content.as_bytes();
let mut out = Vec::new();
let mut depth = 1i32;
let mut i = start + 1;
while i < bytes.len() && depth > 0 {
match bytes[i] {
b'\\' => {
i += 1;
match bytes.get(i) {
Some(b'n') => out.push(b'\n'),
Some(b'r') => out.push(b'\r'),
Some(b't') => out.push(b'\t'),
Some(b'(') => out.push(b'('),
Some(b')') => out.push(b')'),
Some(b'\\') => out.push(b'\\'),
Some(c) if c.is_ascii_digit() => {
let mut val = (*c - b'0') as u32;
for _ in 0..2 {
match bytes.get(i + 1) {
Some(d) if d.is_ascii_digit() => {
val = val * 8 + (*d - b'0') as u32; i += 1;
}
_ => break,
}
}
out.push(val as u8);
}
Some(c) => out.push(*c),
None => {}
}
i += 1;
}
b'(' => { depth += 1; out.push(b'('); i += 1;}
b')' => {
depth -= 1;
if depth > 0 { out.push(b')');}
i += 1;
}
c => { out.push(c); i += 1;}
}
}
(decode_pdf_bytes(&out), i)
}

fn decode_pdf_bytes(bytes: &[u8]) -> String {
if bytes.starts_with(&[0xFE, 0xFF]) {
let units: Vec<u16> = bytes[2..].chunks_exact(2)
.map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
return String::from_utf16_lossy(&units);
}
String::from_utf8_lossy(bytes).into_owned()
}

fn decode_pdf_hex(hex: &str) -> String {
let mut bytes = Vec::new();
let chars: Vec<char> = hex.chars().collect();
for pair in chars.chunks(2) {
let s: String = pair.iter().collect();
let v = u8::from_str_radix(&format!("{s:0<2}"), 16).unwrap_or(0);
bytes.push(v);
}
decode_pdf_bytes(&bytes)
}

pub fn html_title(html: &str) -> Option<String> {
let lower = html.to_lowercase();
let start = lower.find("<title")?;
let gt = lower[start..].find('>')? + start + 1;
let end = lower[gt..].find("</title>")? + gt;
let title = decode_html_entities(html[gt..end].trim());
if title.is_empty() { None} else { Some(title)}
}

/// Very small HTML -> Markdown conversion for snapshots (headings,
/// paragraphs, list items, links, emphasis). Not a full converter.
pub fn html_to_markdown(html: &str) -> String {
let mut s = html.to_string();
for tag in ["script", "style", "noscript", "svg"] {
loop {
let lower = s.to_lowercase();
let Some(start) = lower.find(&format!("<{tag}")) else { break};
let Some(end_rel) = lower[start..].find(&format!("</{tag}>")) else { break};
let end = start + end_rel + tag.len() + 3;
s.replace_range(start..end.min(s.len()), " ");
}
}
let mut out = String::new();
let mut rest = s.as_str();
while let Some(lt) = rest.find('<') {
out.push_str(&rest[..lt]);
let Some(gt_rel) = rest[lt..].find('>') else { break};
let tag = rest[lt + 1..lt + gt_rel].trim().to_lowercase();
let name = tag.trim_start_matches('/').split_whitespace().next().unwrap_or("");
match name {
"h1" if!tag.starts_with('/') => out.push_str("\n\n# "),
"h2" if!tag.starts_with('/') => out.push_str("\n\n## "),
"h3" if!tag.starts_with('/') => out.push_str("\n\n### "),
"p" | "div" | "br" | "tr" => out.push_str("\n\n"),
"li" if!tag.starts_with('/') => out.push_str("\n- "),
"a" if!tag.starts_with('/') => {
if let Some(href) = extract_attr(&tag, "href") {
out.push_str(&format!(" [链接]({href}) "));
}
}
_ => {}
}
rest = &rest[lt + gt_rel + 1..];
}
out.push_str(rest);
let decoded = decode_html_entities(&out);
let mut lines: Vec<String> = Vec::new();
for line in decoded.lines() {
let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
if line.is_empty() {
if lines.last().map(|l: &String|!l.is_empty()).unwrap_or(false) {
lines.push(String::new());
}
} else {
lines.push(line);
}
}
lines.join("\n").trim().to_string()
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
let pos = tag.find(attr)?;
let after = tag[pos + attr.len()..].trim_start_matches(['=', ' ', '"', '\'']);
let end = after.find(['"', '\'', ' ', '>']).unwrap_or(after.len());
let v = &after[..end];
if v.is_empty() { None} else { Some(v.to_string())}
}

pub fn decode_html_entities(s: &str) -> String {
s.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
.replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'")
.replace("&nbsp;", " ")
}

// ---- Scrapbook (cross-project, lives in the data root) ----

/// One Scrapbook entry: reusable fragment / template / reference
/// image kept in `<data-root>/Scrapbook/`, independent of any
/// project (deleting a project never touches it).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScrapItem {
pub id: String,
pub kind: String, // fragment / template / image / note
pub title: String,
pub body: String,
pub tags: String,
/// File name under Scrapbook/files/ for imported images/files.
#[serde(default)]
pub file: String,
pub created_at: i64,
}

pub fn scrapbook_dir(root: &Path) -> PathBuf { root.join("Scrapbook")}

pub fn scrapbook_items(root: &Path) -> Vec<ScrapItem> {
let path = scrapbook_dir(root).join("scrapbook.json");
let Ok(text) = std::fs::read_to_string(&path) else { return Vec::new()};
serde_json::from_str(&text).unwrap_or_default()
}

fn scrapbook_save_all(root: &Path, items: &[ScrapItem]) -> Result<()> {
let dir = scrapbook_dir(root);
std::fs::create_dir_all(dir.join("files"))?;
atomic_write(&dir.join("scrapbook.json"),
serde_json::to_string_pretty(items)?.as_bytes())
}

pub fn scrapbook_add(root: &Path, mut item: ScrapItem) -> Result<ScrapItem> {
anyhow::ensure!(!item.title.trim().is_empty(), "Scrapbook 标题不能为空");
if item.id.is_empty() { item.id = new_id("scrap");}
if item.created_at == 0 { item.created_at = now_secs();}
if item.kind.is_empty() { item.kind = "fragment".into();}
let mut items = scrapbook_items(root);
items.retain(|i| i.id!= item.id);
items.push(item.clone());
scrapbook_save_all(root, &items)?;
Ok(item)
}

pub fn scrapbook_delete(root: &Path, id: &str) -> Result<()> {
let mut items = scrapbook_items(root);
let before = items.len();
if let Some(item) = items.iter().find(|i| i.id == id) {
if!item.file.is_empty() {
let _ = std::fs::remove_file(scrapbook_dir(root).join("files").join(&item.file));
}
}
items.retain(|i| i.id!= id);
anyhow::ensure!(items.len()!= before, "Scrapbook 条目不存在");
scrapbook_save_all(root, &items)
}

pub fn scrapbook_import_file(root: &Path, src: &Path, kind: &str) -> Result<ScrapItem> {
let bytes = std::fs::read(src)
.with_context(|| format!("读取 Scrapbook 导入文件失败: {}", src.display()))?;
let name = src.file_name().map(|n| n.to_string_lossy().into_owned())
.unwrap_or_else(|| "scrap-file".into());
let id = new_id("scrap");
let file = format!("{id}-{name}");
let dir = scrapbook_dir(root).join("files");
std::fs::create_dir_all(&dir)?;
atomic_write(&dir.join(&file), &bytes)?;
scrapbook_add(root, ScrapItem {
id, kind: if kind.is_empty() { "image".into()} else { kind.into()},
title: src.file_stem().map(|s| s.to_string_lossy().into_owned())
.unwrap_or(name),
file,..Default::default()
})
}

impl Project {
/// Copy a Scrapbook entry into this project's Research.
pub fn research_from_scrapbook(&mut self, root: &Path, scrap_id: &str)
-> Result<ResearchItem> {
self.ensure_writable("从 Scrapbook 加入 Research")?;
let item = scrapbook_items(root).into_iter().find(|i| i.id == scrap_id)
.ok_or_else(|| anyhow::anyhow!("Scrapbook 条目不存在"))?;
if!item.file.is_empty() {
let src = scrapbook_dir(root).join("files").join(&item.file);
let mut imported = self.import_research_file(&src)?;
imported.title = item.title.clone();
imported.tags = item.tags.clone();
self.save_research_item(&mut imported)?;
Ok(imported)
} else {
let mut note = ResearchItem {
kind: "note".into(), title: item.title, body: item.body,
tags: item.tags, summary: "来自 Scrapbook".into(),..Default::default()
};
self.save_research_item(&mut note)?;
Ok(note)
}
}
}

// =====================================================================
// R-09 Beat Board / Story Map
// =====================================================================

/// One free-canvas beat card. `act`/`point` place it in the Story
/// Map hierarchy; x/y/group/color/tags serve the Beat Board.
#[derive(Clone, Debug, Default)]
pub struct Beat {
    pub id: String,
    pub title: String,
    pub body: String,
    pub group_name: String,
    pub color: String,
    pub tags: String,
    pub x: f64,
    pub y: f64,
    pub image_ref: String,
    pub act: String,
    pub point: String,
    pub target_words: i64,
    pub target_scenes: i64,
    pub sort: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Flow Line between beats. kind: 因果 / 先后 / 伏笔回收 / 冲突.
/// When both beats are assigned to scenes the line is mirrored into
/// `scene_deps` (shared dependency data, see sync_beat_dep).
#[derive(Clone, Debug, Default)]
pub struct BeatLink {
    pub id: String,
    pub from_beat: String,
    pub to_beat: String,
    pub kind: String,
    pub description: String,
    pub updated_at: i64,
}

pub const BEAT_LINK_KINDS: [&str; 4] = ["因果", "先后", "伏笔回收", "冲突"];

#[derive(Clone, Debug)]
pub struct StoryTemplate {
    pub key: &'static str,
    pub label: &'static str,
    /// (act, [(structure point, target words, target scenes)])
    pub acts: Vec<(&'static str, Vec<(&'static str, i64, i64)>)>,
}

pub fn story_templates() -> Vec<StoryTemplate> {
    vec![
        StoryTemplate { key: "three-act", label: "三幕结构", acts: vec![
            ("第一幕 建置", vec![("开场画面", 3000, 2), ("激励事件", 4000, 2), ("第一转折点", 4000, 2)]),
            ("第二幕 对抗", vec![("中点", 8000, 4), ("一切尽失", 6000, 3), ("第二转折点", 4000, 2)]),
            ("第三幕 解决", vec![("高潮", 6000, 3), ("结局画面", 3000, 2)]),
        ]},
        StoryTemplate { key: "hero", label: "英雄之旅", acts: vec![
            ("启程", vec![("平凡世界", 3000, 2), ("冒险召唤", 3000, 2), ("拒绝召唤", 2000, 1), ("遇见导师", 3000, 2), ("跨越门槛", 3000, 2)]),
            ("启蒙", vec![("试炼盟友敌人", 8000, 4), ("接近洞穴", 4000, 2), ("磨难", 5000, 3), ("奖赏", 3000, 2)]),
            ("归途", vec![("归途", 4000, 2), ("复活", 5000, 3), ("满载而归", 3000, 2)]),
        ]},
        StoryTemplate { key: "seven-point", label: "七点结构", acts: vec![
            ("开端", vec![("钩子", 3000, 2), ("第一情节点", 4000, 2)]),
            ("中段", vec![("第一捏点", 5000, 3), ("中点", 5000, 3), ("第二捏点", 5000, 3)]),
            ("结尾", vec![("第二情节点", 4000, 2), ("解决", 4000, 2)]),
        ]},
        StoryTemplate { key: "save-cat", label: "Save the Cat 节拍表", acts: vec![
            ("第一幕", vec![("开场画面", 2000, 1), ("主题陈述", 2000, 1), ("铺垫", 4000, 2), ("催化剂", 3000, 2), ("争论", 3000, 2), ("进入第二幕", 2000, 1)]),
            ("第二幕", vec![("B 故事", 4000, 2), ("游戏时间", 6000, 3), ("中点", 4000, 2), ("坏人逼近", 5000, 3), ("一切尽失", 4000, 2), ("灵魂黑夜", 3000, 2)]),
            ("第三幕", vec![("进入第三幕", 2000, 1), ("终局", 6000, 3), ("终场画面", 2000, 1)]),
        ]},
        StoryTemplate { key: "qicheng", label: "起承转合", acts: vec![
            ("起", vec![("人物登场", 3000, 2), ("矛盾种子", 3000, 2)]),
            ("承", vec![("矛盾发展", 8000, 4), ("关系深化", 6000, 3)]),
            ("转", vec![("意外转折", 5000, 3), ("危机顶点", 5000, 3)]),
            ("合", vec![("矛盾解决", 5000, 3), ("余韵收束", 3000, 2)]),
        ]},
        StoryTemplate { key: "mystery", label: "悬疑线索", acts: vec![
            ("案发", vec![("案件发生", 4000, 2), ("第一条线索", 3000, 2), ("嫌疑人登场", 5000, 3)]),
            ("调查", vec![("误导线索", 5000, 3), ("动机浮现", 5000, 3), ("关键证据", 4000, 2)]),
            ("揭晓", vec![("推理对质", 5000, 3), ("真相与回收", 4000, 2)]),
        ]},
    ]
}

#[derive(Clone, Debug, Default)]
pub struct ActStat {
    pub act: String,
    pub beats: usize,
    pub done_beats: usize,
    pub target_words: i64,
    pub actual_words: usize,
    pub target_scenes: i64,
    pub actual_scenes: usize,
}

impl Project {
    pub fn beats(&self) -> Vec<Beat> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,title,body,group_name,color,tags,x,y,image_ref,act,point,\
             target_words,target_scenes,sort,created_at,updated_at FROM beats \
             ORDER BY sort, created_at") else { return Vec::new() };
        let rows = stmt.query_map([], |r| Ok(Beat {
            id: r.get(0)?, title: r.get(1)?, body: r.get(2)?, group_name: r.get(3)?,
            color: r.get(4)?, tags: r.get(5)?, x: r.get(6)?, y: r.get(7)?,
            image_ref: r.get(8)?, act: r.get(9)?, point: r.get(10)?,
            target_words: r.get(11)?, target_scenes: r.get(12)?, sort: r.get(13)?,
            created_at: r.get(14)?, updated_at: r.get(15)?,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn save_beat(&mut self, beat: &mut Beat) -> Result<()> {
        self.ensure_writable("保存 Beat 卡片")?;
        anyhow::ensure!(!beat.title.trim().is_empty(), "Beat 标题不能为空");
        if beat.id.is_empty() {
            beat.id = new_id("beat");
            beat.sort = self.beats().len() as i64 + 1;
            // Cascade placement for new cards without a position.
            if beat.x == 0.0 && beat.y == 0.0 {
                let n = self.beats().len() as f64;
                beat.x = 24.0 + (n % 4.0) * 196.0;
                beat.y = 24.0 + (n / 4.0).floor() * 128.0;
            }
        }
        if beat.created_at == 0 { beat.created_at = now_secs(); }
        beat.updated_at = now_secs();
        self.conn.execute(
            "INSERT INTO beats(id,title,body,group_name,color,tags,x,y,image_ref,act,point,\
             target_words,target_scenes,sort,created_at,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16) \
             ON CONFLICT(id) DO UPDATE SET title=?2,body=?3,group_name=?4,color=?5,tags=?6,\
             x=?7,y=?8,image_ref=?9,act=?10,point=?11,target_words=?12,target_scenes=?13,\
             sort=?14,updated_at=?16",
            params![beat.id, beat.title, beat.body, beat.group_name, beat.color, beat.tags,
                    beat.x, beat.y, beat.image_ref, beat.act, beat.point,
                    beat.target_words, beat.target_scenes, beat.sort,
                    beat.created_at, beat.updated_at])?;
        self.touch();
        Ok(())
    }

    pub fn move_beat(&mut self, id: &str, x: f64, y: f64) -> Result<()> {
        self.ensure_writable("移动 Beat 卡片")?;
        let n = self.conn.execute(
            "UPDATE beats SET x=?1,y=?2,updated_at=?3 WHERE id=?4",
            params![x, y, now_secs(), id])?;
        anyhow::ensure!(n == 1, "Beat 不存在");
        Ok(())
    }

    /// What deleting/merging this beat would affect (links + scenes).
    pub fn beat_impact(&self, id: &str) -> String {
        let links = self.beat_links().into_iter()
            .filter(|l| l.from_beat == id || l.to_beat == id).count();
        let scenes = self.beat_scene_ids(id).len();
        format!("关联 Flow Line {links} 条、关联场景 {scenes} 个")
    }

    pub fn delete_beat(&mut self, id: &str, force: bool) -> Result<()> {
        self.ensure_writable("删除 Beat")?;
        let links = self.beat_links().into_iter()
            .filter(|l| l.from_beat == id || l.to_beat == id).count();
        let scenes = self.beat_scene_ids(id).len();
        if !force && (links > 0 || scenes > 0) {
            anyhow::bail!("该 Beat 仍有{}。确认解除全部关联后删除请再次点击确认。",
                self.beat_impact(id));
        }
        if let Some(b) = self.beats().into_iter().find(|b| b.id == id) {
            let _ = self.trash_insert("beat", id, &b.title, serde_json::json!({
                "id": b.id, "title": b.title, "body": b.body, "act": b.act,
                "point": b.point, "tags": b.tags, "group_name": b.group_name,
            }));
        }
        self.conn.execute("DELETE FROM beat_links WHERE from_beat=?1 OR to_beat=?1", params![id])?;
        self.conn.execute("DELETE FROM beat_scenes WHERE beat_id=?1", params![id])?;
        self.conn.execute("DELETE FROM beats WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }

    /// Merge `from` into `into`: scene assignments and flow lines
    /// move over (duplicates/self-lines dropped), then `from` is
    /// deleted. Returns an impact summary.
    pub fn merge_beats(&mut self, into: &str, from: &str) -> Result<String> {
        self.ensure_writable("合并 Beat")?;
        anyhow::ensure!(into != from, "不能把 Beat 合并到自身");
        let beats = self.beats();
        anyhow::ensure!(beats.iter().any(|b| b.id == into), "目标 Beat 不存在");
        anyhow::ensure!(beats.iter().any(|b| b.id == from), "来源 Beat 不存在");
        let impact = self.beat_impact(from);
        for scene_id in self.beat_scene_ids(from) {
            self.conn.execute(
                "INSERT OR IGNORE INTO beat_scenes(beat_id,scene_id) VALUES(?1,?2)",
                params![into, scene_id])?;
        }
        for link in self.beat_links() {
            if link.from_beat == from || link.to_beat == from {
                let f = if link.from_beat == from { into } else { &link.from_beat };
                let t = if link.to_beat == from { into } else { &link.to_beat };
                if f != t {
                    let _ = self.add_beat_link(f, t, &link.kind, &link.description);
                }
            }
        }
        self.delete_beat(from, true)?;
        Ok(format!("已合并（来源 Beat {impact}，关联已转移）"))
    }

    pub fn beat_links(&self) -> Vec<BeatLink> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,from_beat,to_beat,kind,description,updated_at FROM beat_links \
             ORDER BY updated_at") else { return Vec::new() };
        let rows = stmt.query_map([], |r| Ok(BeatLink {
            id: r.get(0)?, from_beat: r.get(1)?, to_beat: r.get(2)?,
            kind: r.get(3)?, description: r.get(4)?, updated_at: r.get(5)?,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn add_beat_link(&mut self, from: &str, to: &str, kind: &str, description: &str)
        -> Result<BeatLink> {
        self.ensure_writable("添加 Flow Line")?;
        anyhow::ensure!(from != to, "Flow Line 不能连接自身");
        let beats = self.beats();
        anyhow::ensure!(beats.iter().any(|b| b.id == from), "起点 Beat 不存在");
        anyhow::ensure!(beats.iter().any(|b| b.id == to), "终点 Beat 不存在");
        let kind = if BEAT_LINK_KINDS.contains(&kind) { kind } else { "先后" };
        if let Some(existing) = self.beat_links().into_iter()
            .find(|l| l.from_beat == from && l.to_beat == to && l.kind == kind) {
            return Ok(existing);
        }
        let link = BeatLink {
            id: new_id("blink"), from_beat: from.into(), to_beat: to.into(),
            kind: kind.into(), description: description.into(), updated_at: now_secs(),
        };
        self.conn.execute(
            "INSERT INTO beat_links(id,from_beat,to_beat,kind,description,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![link.id, link.from_beat, link.to_beat, link.kind,
                    link.description, link.updated_at])?;
        self.sync_beat_dep(&link);
        Ok(link)
    }

    pub fn delete_beat_link(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除 Flow Line")?;
        self.conn.execute("DELETE FROM beat_links WHERE id=?1", params![id])?;
        Ok(())
    }

    /// Mirror a flow line into scene_deps when both beats already
    /// have assigned scenes (shared dependency data with Plot).
    fn sync_beat_dep(&mut self, link: &BeatLink) {
        let from_scenes = self.beat_scene_ids(&link.from_beat);
        let to_scenes = self.beat_scene_ids(&link.to_beat);
        if let (Some(f), Some(t)) = (from_scenes.first(), to_scenes.first()) {
            if f != t && !self.scene_deps().iter()
                .any(|d| &d.from_scene == f && &d.to_scene == t && d.kind == link.kind) {
                let _ = self.add_scene_dep(f, t, &link.kind,
                    &format!("Beat Flow Line：{}", link.description));
            }
        }
    }

    pub fn beat_scene_ids(&self, beat_id: &str) -> Vec<String> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT scene_id FROM beat_scenes WHERE beat_id=?1") else { return Vec::new() };
        let rows = stmt.query_map(params![beat_id], |r| r.get::<_, String>(0));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn scene_beat_ids(&self, scene_id: &str) -> Vec<String> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT beat_id FROM beat_scenes WHERE scene_id=?1") else { return Vec::new() };
        let rows = stmt.query_map(params![scene_id], |r| r.get::<_, String>(0));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn assign_beat_scene(&mut self, beat_id: &str, scene_id: &str, assign: bool)
        -> Result<()> {
        self.ensure_writable("关联 Beat 与场景")?;
        if assign {
            anyhow::ensure!(self.beats().iter().any(|b| b.id == beat_id), "Beat 不存在");
            anyhow::ensure!(self.all_scenes().iter().any(|s| s.id == scene_id), "场景不存在");
            self.conn.execute(
                "INSERT OR IGNORE INTO beat_scenes(beat_id,scene_id) VALUES(?1,?2)",
                params![beat_id, scene_id])?;
            // New assignment may complete flow lines -> mirror deps.
            for link in self.beat_links() {
                if link.from_beat == beat_id || link.to_beat == beat_id {
                    self.sync_beat_dep(&link);
                }
            }
        } else {
            self.conn.execute(
                "DELETE FROM beat_scenes WHERE beat_id=?1 AND scene_id=?2",
                params![beat_id, scene_id])?;
        }
        Ok(())
    }

    /// Create a scene from a beat (in the given chapter, or a new
    /// chapter named after the beat's act) and assign it.
    pub fn beat_to_scene(&mut self, beat_id: &str, chapter_id: &str) -> Result<Scene> {
        self.ensure_writable("由 Beat 生成场景")?;
        let beat = self.beats().into_iter().find(|b| b.id == beat_id)
            .ok_or_else(|| anyhow::anyhow!("Beat 不存在"))?;
        let chapter_id = if chapter_id.is_empty() {
            let act = if beat.act.is_empty() { "节拍场景".to_string() } else { beat.act.clone() };
            match self.chapters().into_iter().find(|c| c.title == act) {
                Some(c) => c.id,
                None => self.add_chapter(&act)?.id,
            }
        } else { chapter_id.to_string() };
        let scene = self.add_scene(&chapter_id, &beat.title)?;
        if !beat.body.trim().is_empty() {
            self.write_scene_body(&scene.id, "zh",
                &format!("<!-- Beat：{} / {} -->\n\n{}", beat.act, beat.point, beat.body))?;
        }
        self.assign_beat_scene(beat_id, &scene.id, true)?;
        Ok(scene)
    }

    /// Apply a Story Map template: creates act/point beats (and,
    /// optionally, one chapter per act for a blank project).
    /// Returns (beats created, chapters created).
    pub fn apply_story_template(&mut self, key: &str, create_chapters: bool)
        -> Result<(usize, usize)> {
        self.ensure_writable("应用故事结构模板")?;
        let template = story_templates().into_iter().find(|t| t.key == key)
            .ok_or_else(|| anyhow::anyhow!("未知故事结构模板: {key}"))?;
        let mut beats = 0;
        let mut chapters = 0;
        for (act_idx, (act, points)) in template.acts.iter().enumerate() {
            if create_chapters
                && !self.chapters().iter().any(|c| &c.title == act) {
                self.add_chapter(act)?;
                chapters += 1;
            }
            for (point_idx, (point, target_words, target_scenes)) in points.iter().enumerate() {
                let mut beat = Beat {
                    title: point.to_string(), act: act.to_string(),
                    point: point.to_string(), group_name: act.to_string(),
                    target_words: *target_words, target_scenes: *target_scenes,
                    x: 24.0 + point_idx as f64 * 196.0,
                    y: 24.0 + act_idx as f64 * 148.0,
                    ..Default::default()
                };
                self.save_beat(&mut beat)?;
                beats += 1;
            }
        }
        self.log_activity(&format!("应用故事结构模板「{}」", template.label));
        Ok((beats, chapters))
    }

    /// Story Map target-vs-actual per act. A beat counts as done
    /// when at least one assigned scene has body text.
    pub fn story_map_stats(&self) -> Vec<ActStat> {
        let mut order: Vec<String> = Vec::new();
        let mut map: HashMap<String, ActStat> = HashMap::new();
        for beat in self.beats() {
            let act = if beat.act.is_empty() { "未分幕".to_string() } else { beat.act.clone() };
            if !map.contains_key(&act) { order.push(act.clone()); }
            let stat = map.entry(act.clone()).or_insert_with(|| ActStat {
                act, ..Default::default()
            });
            stat.beats += 1;
            stat.target_words += beat.target_words;
            stat.target_scenes += beat.target_scenes;
            let scene_ids = self.beat_scene_ids(&beat.id);
            stat.actual_scenes += scene_ids.len();
            let mut words = 0;
            for sid in &scene_ids {
                words += count_words(&self.read_scene_body(sid, "zh"));
            }
            stat.actual_words += words;
            if words > 0 { stat.done_beats += 1; }
        }
        order.into_iter().filter_map(|a| map.remove(&a)).collect()
    }
}

// =====================================================================
// R-10 Structure reorganisation preview / undo
// =====================================================================

#[derive(Clone, Debug, Default)]
pub struct ImpactPreview {
    pub description: String,
    pub affected_scenes: usize,
    pub affected_deps: usize,
    pub timeline_refs: usize,
    pub export_order_before: Vec<String>,
    pub export_order_after: Vec<String>,
    pub warnings: Vec<String>,
}

impl ImpactPreview {
    pub fn summary(&self) -> String {
        let mut s = format!(
            "{}：影响场景 {} 个、场景依赖 {} 条、时间线引用 {} 处。导出顺序：{} → {}",
            self.description, self.affected_scenes, self.affected_deps,
            self.timeline_refs,
            self.export_order_before.join(" / "),
            self.export_order_after.join(" / "));
        for w in &self.warnings { s.push_str(&format!("\n⚠ {w}")); }
        s
    }
}

#[derive(Clone, Debug, Default)]
pub struct StructureOp {
    pub id: String,
    pub created_at: i64,
    pub kind: String,
    pub description: String,
    pub undone: bool,
}

impl Project {
    fn structure_state_json(&self) -> serde_json::Value {
        let chapters: Vec<_> = self.chapters().iter().map(|c| serde_json::json!({
            "id": c.id, "title": c.title, "sort": c.sort, "status": c.status,
        })).collect();
        let scenes: Vec<_> = self.all_scenes().iter().map(|s| serde_json::json!({
            "id": s.id, "chapter_id": s.chapter_id, "title": s.title, "sort": s.sort,
            "status": s.status, "pov": s.pov, "location": s.location,
            "conflict": s.conflict,
        })).collect();
        serde_json::json!({ "chapters": chapters, "scenes": scenes })
    }

    fn export_order_titles(&self) -> Vec<String> {
        let mut out = Vec::new();
        for ch in self.chapters() {
            for sc in self.scenes(&ch.id) {
                out.push(format!("{}/{}", ch.title, sc.title));
            }
        }
        out
    }

    fn impact_for(&self, description: &str, scene_ids: &[String],
                  order_after: Vec<String>) -> ImpactPreview {
        let set: HashSet<&str> = scene_ids.iter().map(|s| s.as_str()).collect();
        let deps = self.scene_deps().iter()
            .filter(|d| set.contains(d.from_scene.as_str())
                || set.contains(d.to_scene.as_str())).count();
        let timeline_refs = scene_ids.iter()
            .filter(|id| !self.entity_meta("scene", id).timeline_event_id.is_empty())
            .count();
        let mut warnings = Vec::new();
        // Dependency order inversion in the simulated new order.
        let pos: HashMap<&str, usize> = order_after.iter().enumerate()
            .map(|(i, t)| (t.as_str(), i)).collect();
        let title_of: HashMap<String, String> = self.all_scenes().iter().map(|s| {
            let ch = self.chapters().into_iter()
                .find(|c| c.id == s.chapter_id).map(|c| c.title).unwrap_or_default();
            (s.id.clone(), format!("{ch}/{}", s.title))
        }).collect();
        for d in self.scene_deps() {
            if let (Some(f), Some(t)) = (title_of.get(&d.from_scene), title_of.get(&d.to_scene)) {
                if let (Some(fp), Some(tp)) = (pos.get(f.as_str()), pos.get(t.as_str())) {
                    if fp > tp {
                        warnings.push(format!(
                            "依赖「{}」({}) 在新顺序中位于「{}」之后，可能倒置因果",
                            f, d.kind, t));
                    }
                }
            }
        }
        ImpactPreview {
            description: description.to_string(),
            affected_scenes: scene_ids.len(),
            affected_deps: deps,
            timeline_refs,
            export_order_before: self.export_order_titles(),
            export_order_after: order_after,
            warnings,
        }
    }

    fn simulated_order_move_scenes(&self, scene_ids: &[String],
                                   target_chapter: &str, index: usize) -> Vec<String> {
        let moving: HashSet<&str> = scene_ids.iter().map(|s| s.as_str()).collect();
        let titles: HashMap<String, String> = self.all_scenes().iter()
            .map(|s| (s.id.clone(), s.title.clone())).collect();
        let mut out = Vec::new();
        for ch in self.chapters() {
            let mut ids: Vec<String> = self.scenes(&ch.id).iter()
                .map(|s| s.id.clone())
                .filter(|id| !moving.contains(id.as_str())).collect();
            if ch.id == target_chapter {
                let pos = index.min(ids.len());
                for (i, id) in scene_ids.iter().enumerate() {
                    ids.insert(pos + i, id.clone());
                }
            }
            for id in ids {
                out.push(format!("{}/{}", ch.title,
                    titles.get(&id).cloned().unwrap_or_default()));
            }
        }
        out
    }

    pub fn preview_move_scenes(&self, scene_ids: &[String], target_chapter: &str,
                               index: usize) -> ImpactPreview {
        let target = self.chapters().into_iter().find(|c| c.id == target_chapter)
            .map(|c| c.title).unwrap_or_default();
        self.impact_for(&format!("批量移动 {} 个场景到「{}」", scene_ids.len(), target),
            scene_ids, self.simulated_order_move_scenes(scene_ids, target_chapter, index))
    }

    /// Record a structure op (before/after states + bodies of scenes
    /// created by the op, for redo). Entity ids never change.
    fn record_structure_op(&mut self, kind: &str, description: &str,
                           before: serde_json::Value) -> Result<String> {
        let after = self.structure_state_json();
        let before_ids: HashSet<String> = before["scenes"].as_array()
            .map(|a| a.iter().filter_map(|s| s["id"].as_str().map(String::from)).collect())
            .unwrap_or_default();
        let mut bodies = serde_json::Map::new();
        for sc in self.all_scenes() {
            if !before_ids.contains(&sc.id) {
                bodies.insert(sc.id.clone(), serde_json::json!({
                    "zh": self.read_scene_body(&sc.id, "zh"),
                    "en": self.read_scene_body(&sc.id, "en"),
                }));
            }
        }
        // A new op invalidates the redo stack.
        self.conn.execute("DELETE FROM structure_ops WHERE undone=1", [])?;
        let id = new_id("sop");
        let payload = serde_json::json!({
            "before": before, "after": after, "bodies": bodies,
        });
        self.conn.execute(
            "INSERT INTO structure_ops(id,created_at,kind,description,payload,undone) \
             VALUES(?1,?2,?3,?4,?5,0)",
            params![id, now_secs(), kind, description, payload.to_string()])?;
        self.log_activity(description);
        Ok(id)
    }

    pub fn apply_move_scenes(&mut self, scene_ids: &[String], target_chapter: &str,
                             index: usize) -> Result<ImpactPreview> {
        self.ensure_writable("批量移动场景")?;
        anyhow::ensure!(!scene_ids.is_empty(), "请先选择要移动的场景");
        anyhow::ensure!(self.chapters().iter().any(|c| c.id == target_chapter),
            "目标章节不存在");
        let preview = self.preview_move_scenes(scene_ids, target_chapter, index);
        let before = self.structure_state_json();
        for (i, id) in scene_ids.iter().enumerate() {
            self.move_scene_to(id, target_chapter, index + i)?;
        }
        self.record_structure_op("move_scenes", &preview.description, before)?;
        Ok(preview)
    }

    pub fn preview_move_chapters(&self, chapter_ids: &[String], target_index: usize)
        -> ImpactPreview {
        let chapters = self.chapters();
        let moving: Vec<&Chapter> = chapter_ids.iter()
            .filter_map(|id| chapters.iter().find(|c| &c.id == id)).collect();
        let mut rest: Vec<&Chapter> = chapters.iter()
            .filter(|c| !chapter_ids.contains(&c.id)).collect();
        let pos = target_index.min(rest.len());
        for (i, ch) in moving.iter().enumerate() { rest.insert(pos + i, ch); }
        let mut order_after = Vec::new();
        let mut scene_ids = Vec::new();
        for ch in &rest {
            for sc in self.scenes(&ch.id) {
                order_after.push(format!("{}/{}", ch.title, sc.title));
                if chapter_ids.contains(&ch.id) { scene_ids.push(sc.id.clone()); }
            }
        }
        self.impact_for(&format!("批量移动 {} 个章节", chapter_ids.len()),
            &scene_ids, order_after)
    }

    pub fn apply_move_chapters(&mut self, chapter_ids: &[String], target_index: usize)
        -> Result<ImpactPreview> {
        self.ensure_writable("批量移动章节")?;
        anyhow::ensure!(!chapter_ids.is_empty(), "请先选择要移动的章节");
        let preview = self.preview_move_chapters(chapter_ids, target_index);
        let before = self.structure_state_json();
        let chapters = self.chapters();
        let moving: Vec<String> = chapter_ids.iter()
            .filter(|id| chapters.iter().any(|c| &c.id == *id)).cloned().collect();
        let mut rest: Vec<String> = chapters.iter().map(|c| c.id.clone())
            .filter(|id| !moving.contains(id)).collect();
        let pos = target_index.min(rest.len());
        for (i, id) in moving.iter().enumerate() { rest.insert(pos + i, id.clone()); }
        for (i, id) in rest.iter().enumerate() {
            self.conn.execute("UPDATE chapters SET sort=?1 WHERE id=?2",
                params![i as i64 + 1, id])?;
        }
        self.record_structure_op("move_chapters", &preview.description, before)?;
        self.touch();
        Ok(preview)
    }

    pub fn preview_merge_chapters(&self, source: &str, target: &str) -> ImpactPreview {
        let scene_ids: Vec<String> = self.scenes(source).iter().map(|s| s.id.clone()).collect();
        let src_title = self.chapters().into_iter().find(|c| c.id == source)
            .map(|c| c.title).unwrap_or_default();
        let dst_title = self.chapters().into_iter().find(|c| c.id == target)
            .map(|c| c.title).unwrap_or_default();
        let mut order_after = Vec::new();
        for ch in self.chapters() {
            if ch.id == source { continue; }
            for sc in self.scenes(&ch.id) {
                order_after.push(format!("{}/{}", ch.title, sc.title));
            }
            if ch.id == target {
                for sc in self.scenes(source) {
                    order_after.push(format!("{}/{}", ch.title, sc.title));
                }
            }
        }
        self.impact_for(&format!("合并章节「{src_title}」到「{dst_title}」"),
            &scene_ids, order_after)
    }

    pub fn merge_chapters(&mut self, source: &str, target: &str) -> Result<ImpactPreview> {
        self.ensure_writable("合并章节")?;
        anyhow::ensure!(source != target, "不能把章节合并到自身");
        let preview = self.preview_merge_chapters(source, target);
        let before = self.structure_state_json();
        let base = self.scenes(target).len();
        for (i, sc) in self.scenes(source).iter().enumerate() {
            self.move_scene_to(&sc.id, target, base + i)?;
        }
        // Chapter row removed directly (scenes already moved; undo
        // recreates it with the same id from the op payload).
        self.conn.execute("DELETE FROM chapters WHERE id=?1", params![source])?;
        self.record_structure_op("merge_chapters", &preview.description, before)?;
        self.touch();
        Ok(preview)
    }

    pub fn preview_split_chapter(&self, chapter_id: &str, scene_ids: &[String],
                                 new_title: &str) -> ImpactPreview {
        let ch_title = self.chapters().into_iter().find(|c| c.id == chapter_id)
            .map(|c| c.title).unwrap_or_default();
        let moving: HashSet<&str> = scene_ids.iter().map(|s| s.as_str()).collect();
        let mut order_after = Vec::new();
        for ch in self.chapters() {
            for sc in self.scenes(&ch.id) {
                if moving.contains(sc.id.as_str()) { continue; }
                order_after.push(format!("{}/{}", ch.title, sc.title));
            }
            if ch.id == chapter_id {
                for sc in self.scenes(chapter_id) {
                    if moving.contains(sc.id.as_str()) {
                        order_after.push(format!("{new_title}/{}", sc.title));
                    }
                }
            }
        }
        self.impact_for(&format!("拆分章节「{ch_title}」：{} 个场景到新章「{new_title}」",
            scene_ids.len()), scene_ids, order_after)
    }

    pub fn split_chapter(&mut self, chapter_id: &str, scene_ids: &[String],
                         new_title: &str) -> Result<(Chapter, ImpactPreview)> {
        self.ensure_writable("拆分章节")?;
        anyhow::ensure!(!scene_ids.is_empty(), "请先选择要拆出的场景");
        anyhow::ensure!(!new_title.trim().is_empty(), "新章节标题不能为空");
        let preview = self.preview_split_chapter(chapter_id, scene_ids, new_title);
        let before = self.structure_state_json();
        let new_chapter = self.add_chapter(new_title.trim())?;
        // Place the new chapter right after the source chapter.
        let mut ids: Vec<String> = self.chapters().iter().map(|c| c.id.clone())
            .filter(|id| id != &new_chapter.id).collect();
        let pos = ids.iter().position(|id| id == chapter_id).map(|p| p + 1)
            .unwrap_or(ids.len());
        ids.insert(pos, new_chapter.id.clone());
        for (i, id) in ids.iter().enumerate() {
            self.conn.execute("UPDATE chapters SET sort=?1 WHERE id=?2",
                params![i as i64 + 1, id])?;
        }
        for (i, id) in scene_ids.iter().enumerate() {
            self.move_scene_to(id, &new_chapter.id, i)?;
        }
        self.record_structure_op("split_chapter", &preview.description, before)?;
        Ok((new_chapter, preview))
    }

    pub fn preview_copy_chapter(&self, chapter_id: &str, new_title: &str) -> ImpactPreview {
        let scene_ids: Vec<String> = self.scenes(chapter_id).iter()
            .map(|s| s.id.clone()).collect();
        let mut order_after = self.export_order_titles();
        for sc in self.scenes(chapter_id) {
            order_after.push(format!("{new_title}/{}", sc.title));
        }
        self.impact_for(&format!("复制章节为模板「{new_title}」（新场景为副本，正文复制）"),
            &scene_ids, order_after)
    }

    /// Copy a chapter (scenes + zh/en bodies) as a template chapter.
    /// Copies get fresh ids; originals and bilingual pairing of the
    /// originals are untouched.
    pub fn copy_chapter_as_template(&mut self, chapter_id: &str, new_title: &str)
        -> Result<(Chapter, ImpactPreview)> {
        self.ensure_writable("复制章节为模板")?;
        anyhow::ensure!(!new_title.trim().is_empty(), "模板章节标题不能为空");
        let preview = self.preview_copy_chapter(chapter_id, new_title);
        let before = self.structure_state_json();
        let new_chapter = self.add_chapter(new_title.trim())?;
        for sc in self.scenes(chapter_id) {
            let copy = self.add_scene(&new_chapter.id, &sc.title)?;
            for lang in ["zh", "en"] {
                let body = self.read_scene_body(&sc.id, lang);
                if !body.is_empty() {
                    atomic_write(&self.scene_path(&copy.id, lang), body.as_bytes())?;
                }
            }
        }
        self.record_structure_op("copy_template", &preview.description, before)?;
        Ok((new_chapter, preview))
    }

    pub fn structure_ops(&self) -> Vec<StructureOp> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,created_at,kind,description,undone FROM structure_ops \
             ORDER BY created_at DESC, rowid DESC") else { return Vec::new() };
        let rows = stmt.query_map([], |r| Ok(StructureOp {
            id: r.get(0)?, created_at: r.get(1)?, kind: r.get(2)?,
            description: r.get(3)?, undone: r.get::<_, i64>(4)? != 0,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    fn apply_structure_state(&mut self, target: &serde_json::Value,
                             other: &serde_json::Value,
                             bodies: &serde_json::Value) -> Result<()> {
        let target_scenes: HashSet<String> = target["scenes"].as_array()
            .map(|a| a.iter().filter_map(|s| s["id"].as_str().map(String::from)).collect())
            .unwrap_or_default();
        // Scenes created by the op disappear on undo (into trash).
        if let Some(scenes) = other["scenes"].as_array() {
            for s in scenes {
                if let Some(id) = s["id"].as_str() {
                    if !target_scenes.contains(id)
                        && self.all_scenes().iter().any(|x| x.id == id) {
                        self.delete_scene(id)?;
                    }
                }
            }
        }
        if let Some(chapters) = target["chapters"].as_array() {
            for c in chapters {
                self.conn.execute(
                    "INSERT INTO chapters(id,title,sort,status,updated_at) VALUES(?1,?2,?3,?4,?5) \
                     ON CONFLICT(id) DO UPDATE SET title=?2,sort=?3,status=?4",
                    params![c["id"].as_str().unwrap_or_default(),
                            c["title"].as_str().unwrap_or_default(),
                            c["sort"].as_i64().unwrap_or(0),
                            c["status"].as_str().unwrap_or("Draft"), now_secs()])?;
            }
        }
        if let Some(scenes) = target["scenes"].as_array() {
            for s in scenes {
                let id = s["id"].as_str().unwrap_or_default();
                if self.all_scenes().iter().any(|x| x.id == id) {
                    self.conn.execute(
                        "UPDATE scenes SET chapter_id=?1,title=?2,sort=?3 WHERE id=?4",
                        params![s["chapter_id"].as_str().unwrap_or_default(),
                                s["title"].as_str().unwrap_or_default(),
                                s["sort"].as_i64().unwrap_or(0), id])?;
                } else {
                    self.conn.execute(
                        "INSERT INTO scenes(id,chapter_id,title,sort,status,pov,location,conflict,updated_at) \
                         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                        params![id, s["chapter_id"].as_str().unwrap_or_default(),
                                s["title"].as_str().unwrap_or_default(),
                                s["sort"].as_i64().unwrap_or(0),
                                s["status"].as_str().unwrap_or("Draft"),
                                s["pov"].as_str().unwrap_or_default(),
                                s["location"].as_str().unwrap_or_default(),
                                s["conflict"].as_str().unwrap_or_default(), now_secs()])?;
                    for lang in ["zh", "en"] {
                        let body = bodies[id][lang].as_str().unwrap_or_default();
                        atomic_write(&self.scene_path(id, lang), body.as_bytes())?;
                    }
                }
            }
        }
        let target_chapters: HashSet<String> = target["chapters"].as_array()
            .map(|a| a.iter().filter_map(|c| c["id"].as_str().map(String::from)).collect())
            .unwrap_or_default();
        for ch in self.chapters() {
            if !target_chapters.contains(&ch.id) && self.scenes(&ch.id).is_empty() {
                self.conn.execute("DELETE FROM chapters WHERE id=?1", params![ch.id])?;
            }
        }
        self.touch();
        Ok(())
    }

    fn structure_op_payload(&self, id: &str) -> Result<serde_json::Value> {
        let text: String = self.conn.query_row(
            "SELECT payload FROM structure_ops WHERE id=?1", params![id],
            |r| r.get(0)).context("结构操作记录不存在")?;
        Ok(serde_json::from_str(&text)?)
    }

    pub fn undo_structure_op(&mut self) -> Result<String> {
        self.ensure_writable("撤销结构操作")?;
        let op = self.structure_ops().into_iter().find(|o| !o.undone)
            .ok_or_else(|| anyhow::anyhow!("没有可撤销的结构操作"))?;
        let payload = self.structure_op_payload(&op.id)?;
        self.apply_structure_state(&payload["before"], &payload["after"], &payload["bodies"])?;
        self.conn.execute("UPDATE structure_ops SET undone=1 WHERE id=?1", params![op.id])?;
        Ok(format!("已撤销：{}", op.description))
    }

    pub fn redo_structure_op(&mut self) -> Result<String> {
        self.ensure_writable("重做结构操作")?;
        // Oldest undone op first (ops list is newest-first).
        let op = self.structure_ops().into_iter().rev().find(|o| o.undone)
            .ok_or_else(|| anyhow::anyhow!("没有可重做的结构操作"))?;
        let payload = self.structure_op_payload(&op.id)?;
        self.apply_structure_state(&payload["after"], &payload["before"], &payload["bodies"])?;
        self.conn.execute("UPDATE structure_ops SET undone=0 WHERE id=?1", params![op.id])?;
        Ok(format!("已重做：{}", op.description))
    }

    /// Restore structure to before a specific op (its snapshot).
    pub fn restore_structure_before_op(&mut self, op_id: &str) -> Result<String> {
        self.ensure_writable("恢复到结构操作前")?;
        let op = self.structure_ops().into_iter().find(|o| o.id == op_id)
            .ok_or_else(|| anyhow::anyhow!("结构操作记录不存在"))?;
        let payload = self.structure_op_payload(op_id)?;
        let current = self.structure_state_json();
        self.apply_structure_state(&payload["before"], &current, &payload["bodies"])?;
        self.conn.execute(
            "UPDATE structure_ops SET undone=1 WHERE created_at>=?1",
            params![op.created_at])?;
        Ok(format!("已恢复到「{}」之前", op.description))
    }

    /// Post-reorganisation checks: report only, never edits.
    pub fn structure_post_check(&self) -> Vec<String> {
        let mut out = Vec::new();
        let edges: Vec<(String, String)> = self.scene_deps().iter()
            .map(|d| (d.from_scene.clone(), d.to_scene.clone())).collect();
        if let Some(cycle) = crate::checks::find_dep_cycle(&edges) {
            let titles: HashMap<String, String> = self.all_scenes().iter()
                .map(|s| (s.id.clone(), s.title.clone())).collect();
            out.push(format!("场景依赖成环：{}",
                cycle.iter().map(|id| titles.get(id).cloned().unwrap_or_else(|| id.clone()))
                    .collect::<Vec<_>>().join(" → ")));
        }
        for issue in self.timeline_issues() {
            out.push(format!("时间线矛盾：{}", issue.message));
        }
        let names: HashSet<String> = self.characters().iter()
            .flat_map(|c| {
                let mut v = vec![c.name.clone()];
                v.extend(split_names(&c.aliases));
                v
            }).collect();
        for sc in self.all_scenes() {
            let meta = self.entity_meta("scene", &sc.id);
            for name in split_names(&meta.characters_present) {
                if !names.contains(&name) {
                    out.push(format!("出场缺失：场景「{}」出场人物「{}」无人物档案",
                        sc.title, name));
                }
            }
            if !sc.pov.trim().is_empty() && !names.contains(sc.pov.trim()) {
                out.push(format!("出场缺失：场景「{}」POV「{}」无人物档案",
                    sc.title, sc.pov.trim()));
            }
        }
        if out.is_empty() {
            out.push("结构检查通过：无依赖环、无时间线矛盾、出场人物均有档案。".into());
        }
        out
    }
}

// =====================================================================
// R-24 Graph / entity enhancement
// =====================================================================

/// Character fields beyond the base card (R-24).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CharacterExt {
    #[serde(default)] pub catchphrase: String,   // 口癖
    #[serde(default)] pub speech_style: String,  // 说话风格
    #[serde(default)] pub motivation: String,    // 目标/动机（细化）
    #[serde(default)] pub fear: String,          // 恐惧
    #[serde(default)] pub arc_stage: String,     // 弧线阶段
    #[serde(default)] pub faction: String,       // 阵营
    #[serde(default)] pub family: String,        // 家族
}

/// World-entry fields beyond the base card (R-24).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WorldExt {
    #[serde(default)] pub parent_id: String,     // 层级分类：父条目
    #[serde(default)] pub aliases: String,       // 别名/同义词（逗号分隔）
    #[serde(default)] pub image_path: String,    // 图片/地图路径
    #[serde(default)] pub valid_from: String,    // 时间有效性起
    #[serde(default)] pub valid_to: String,      // 时间有效性止
    #[serde(default)] pub source_url: String,    // 来源链接
}

#[derive(Clone, Debug, Default)]
pub struct MapHotspot {
    pub id: String,
    pub world_id: String,
    pub label: String,
    pub x: f64, // 0..1 relative
    pub y: f64,
    pub linked_world_id: String,
    pub note: String,
}

#[derive(Clone, Debug, Default)]
pub struct AppearanceStat {
    pub kind: String,
    pub id: String,
    pub name: String,
    pub first_scene: String,
    pub last_scene: String,
    pub scenes: usize,
    pub mentions: usize,
}

impl Project {
    fn entity_ext_json(&self, kind: &str, id: &str) -> serde_json::Value {
        self.conn.query_row(
            "SELECT data FROM entity_ext WHERE entity_kind=?1 AND entity_id=?2",
            params![kind, id], |r| r.get::<_, String>(0))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_else(|| serde_json::json!({}))
    }

    fn save_entity_ext_json(&mut self, kind: &str, id: &str,
                            data: serde_json::Value) -> Result<()> {
        self.ensure_writable("保存实体扩展字段")?;
        self.conn.execute(
            "INSERT INTO entity_ext(entity_kind,entity_id,data,updated_at) VALUES(?1,?2,?3,?4) \
             ON CONFLICT(entity_kind,entity_id) DO UPDATE SET data=?3,updated_at=?4",
            params![kind, id, data.to_string(), now_secs()])?;
        Ok(())
    }

    pub fn character_ext(&self, id: &str) -> CharacterExt {
        serde_json::from_value(self.entity_ext_json("character", id)).unwrap_or_default()
    }
    pub fn save_character_ext(&mut self, id: &str, ext: &CharacterExt) -> Result<()> {
        anyhow::ensure!(self.characters().iter().any(|c| c.id == id), "人物不存在");
        self.save_entity_ext_json("character", id, serde_json::to_value(ext)?)
    }
    pub fn world_ext(&self, id: &str) -> WorldExt {
        serde_json::from_value(self.entity_ext_json("world", id)).unwrap_or_default()
    }
    pub fn save_world_ext(&mut self, id: &str, ext: &WorldExt) -> Result<()> {
        anyhow::ensure!(self.world_entries().iter().any(|e| e.id == id), "世界观条目不存在");
        if !ext.parent_id.is_empty() {
            anyhow::ensure!(ext.parent_id != id, "父条目不能是自身");
            anyhow::ensure!(self.world_entries().iter().any(|e| e.id == ext.parent_id),
                "父条目不存在");
        }
        self.save_entity_ext_json("world", id, serde_json::to_value(ext)?)
    }

    /// Relation strength (1..5) and direction (双向/单向).
    pub fn set_relation_meta(&mut self, relation_id: &str, strength: i64,
                             direction: &str) -> Result<()> {
        self.ensure_writable("保存关系强度/方向")?;
        let direction = if direction == "单向" { "单向" } else { "双向" };
        let n = self.conn.execute(
            "UPDATE relations SET strength=?1, direction=?2, updated_at=?3 WHERE id=?4",
            params![strength.clamp(1, 5), direction, now_secs(), relation_id])?;
        anyhow::ensure!(n == 1, "关系不存在");
        Ok(())
    }

    pub fn relation_meta(&self, relation_id: &str) -> (i64, String) {
        self.conn.query_row(
            "SELECT strength,direction FROM relations WHERE id=?1",
            params![relation_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .unwrap_or((3, "双向".into()))
    }

    pub fn add_map_hotspot(&mut self, hotspot: &mut MapHotspot) -> Result<()> {
        self.ensure_writable("保存地图热点")?;
        anyhow::ensure!(self.world_entries().iter().any(|e| e.id == hotspot.world_id),
            "地图条目不存在");
        if hotspot.id.is_empty() { hotspot.id = new_id("hot"); }
        hotspot.x = hotspot.x.clamp(0.0, 1.0);
        hotspot.y = hotspot.y.clamp(0.0, 1.0);
        self.conn.execute(
            "INSERT INTO map_hotspots(id,world_id,label,x,y,linked_world_id,note,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(id) DO UPDATE SET \
             world_id=?2,label=?3,x=?4,y=?5,linked_world_id=?6,note=?7,updated_at=?8",
            params![hotspot.id, hotspot.world_id, hotspot.label, hotspot.x, hotspot.y,
                    hotspot.linked_world_id, hotspot.note, now_secs()])?;
        Ok(())
    }

    pub fn map_hotspots(&self, world_id: &str) -> Vec<MapHotspot> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,world_id,label,x,y,linked_world_id,note FROM map_hotspots \
             WHERE world_id=?1 ORDER BY label") else { return Vec::new() };
        let rows = stmt.query_map(params![world_id], |r| Ok(MapHotspot {
            id: r.get(0)?, world_id: r.get(1)?, label: r.get(2)?,
            x: r.get(3)?, y: r.get(4)?, linked_world_id: r.get(5)?, note: r.get(6)?,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn delete_map_hotspot(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除地图热点")?;
        self.conn.execute("DELETE FROM map_hotspots WHERE id=?1", params![id])?;
        Ok(())
    }

    /// Alias index: (alias, kind, entity id, canonical name).
    /// Includes character aliases and world aliases/synonyms.
    pub fn alias_index(&self) -> Vec<(String, String, String, String)> {
        let mut out = Vec::new();
        for c in self.characters() {
            for alias in split_names(&c.aliases) {
                out.push((alias, "character".into(), c.id.clone(), c.name.clone()));
            }
        }
        for e in self.world_entries() {
            for alias in split_names(&self.world_ext(&e.id).aliases) {
                out.push((alias, "world".into(), e.id.clone(), e.title.clone()));
            }
        }
        out
    }

    /// Aliases claimed by more than one entity (ambiguity warning).
    pub fn ambiguous_aliases(&self) -> Vec<(String, Vec<String>)> {
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        for (alias, _kind, _id, name) in self.alias_index() {
            map.entry(alias).or_default().push(name);
        }
        // A name that is also another entity's alias is ambiguous too.
        for c in self.characters() {
            if let Some(names) = map.get_mut(&c.name) {
                if !names.contains(&c.name) { names.push(c.name.clone()); }
            }
        }
        let mut out: Vec<_> = map.into_iter().filter(|(_, v)| v.len() > 1).collect();
        out.sort();
        out
    }

    pub fn resolve_alias(&self, name: &str) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        for c in self.characters() {
            if c.name == name || split_names(&c.aliases).iter().any(|a| a == name) {
                out.push(("character".into(), c.id.clone(), c.name.clone()));
            }
        }
        for e in self.world_entries() {
            if e.title == name
                || split_names(&self.world_ext(&e.id).aliases).iter().any(|a| a == name) {
                out.push(("world".into(), e.id.clone(), e.title.clone()));
            }
        }
        out
    }

    /// Alias-merged appearance statistics with first/last scene.
    pub fn appearance_stats(&self) -> Vec<AppearanceStat> {
        let scenes = self.all_scenes();
        let bodies: Vec<String> = scenes.iter()
            .map(|s| self.read_scene_body(&s.id, "zh")).collect();
        let mut out = Vec::new();
        let mut stat_for = |kind: &str, id: &str, name: &str, aliases: &[String]| {
            let mut first = String::new();
            let mut last = String::new();
            let mut scene_count = 0;
            let mut mentions = 0;
            for (sc, body) in scenes.iter().zip(&bodies) {
                let mut n = count_occurrences(body, name);
                for alias in aliases {
                    n += count_alias_occurrences(body, name, alias);
                }
                if n > 0 {
                    if first.is_empty() { first = sc.title.clone(); }
                    last = sc.title.clone();
                    scene_count += 1;
                    mentions += n;
                }
            }
            AppearanceStat {
                kind: kind.into(), id: id.into(), name: name.into(),
                first_scene: first, last_scene: last,
                scenes: scene_count, mentions,
            }
        };
        for c in self.characters() {
            out.push(stat_for("character", &c.id, &c.name, &split_names(&c.aliases)));
        }
        for e in self.world_entries() {
            let aliases = split_names(&self.world_ext(&e.id).aliases);
            out.push(stat_for("world", &e.id, &e.title, &aliases));
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.mentions));
        out
    }

    /// Appearance matrix: rows = characters, columns = chapters,
    /// cells = alias-merged mention counts.
    pub fn appearance_matrix(&self) -> (Vec<String>, Vec<(String, Vec<usize>)>) {
        let chapters = self.chapters();
        let headers: Vec<String> = chapters.iter().map(|c| c.title.clone()).collect();
        let chapter_bodies: Vec<Vec<String>> = chapters.iter().map(|ch| {
            self.scenes(&ch.id).iter()
                .map(|s| self.read_scene_body(&s.id, "zh")).collect()
        }).collect();
        let mut rows = Vec::new();
        for c in self.characters() {
            let aliases = split_names(&c.aliases);
            let cells = chapter_bodies.iter().map(|bodies| {
                bodies.iter().map(|body| {
                    count_occurrences(body, &c.name)
                        + aliases.iter().map(|a| count_alias_occurrences(body, &c.name, a))
                            .sum::<usize>()
                }).sum()
            }).collect();
            rows.push((c.name.clone(), cells));
        }
        (headers, rows)
    }

    /// Relation matrix: rows/columns = characters, cells =
    /// "kind·强度" (empty when unrelated; 单向 only fills one cell).
    pub fn relation_matrix(&self) -> (Vec<String>, Vec<(String, Vec<String>)>) {
        let chars = self.characters();
        let names: Vec<String> = chars.iter().map(|c| c.name.clone()).collect();
        let mut grid = vec![vec![String::new(); chars.len()]; chars.len()];
        for rel in self.relations() {
            let (strength, direction) = self.relation_meta(&rel.id);
            let cell = format!("{}·{}", rel.kind, strength);
            if let (Some(i), Some(j)) = (
                chars.iter().position(|c| c.id == rel.from_id),
                chars.iter().position(|c| c.id == rel.to_id),
            ) {
                grid[i][j] = cell.clone();
                if direction != "单向" { grid[j][i] = cell; }
            }
        }
        (names.clone(), names.into_iter().zip(grid).collect())
    }

    /// Mentions in bodies without an explicit @/# link
    /// (Obsidian-style unlinked mentions), alias-merged.
    pub fn unlinked_mentions(&self) -> Vec<(String, String, String, usize)> {
        let mut out = Vec::new();
        for sc in self.all_scenes() {
            let body = self.read_scene_body(&sc.id, "zh");
            let at = extract_mentions(&body, '@');
            let hash = extract_mentions(&body, '#');
            for c in self.characters() {
                let aliases = split_names(&c.aliases);
                let linked = at.iter().any(|m| m == &c.name || aliases.contains(m));
                if linked { continue; }
                let n = count_occurrences(&body, &c.name)
                    + aliases.iter().map(|a| count_alias_occurrences(&body, &c.name, a))
                        .sum::<usize>();
                if n > 0 {
                    out.push((sc.title.clone(), "character".into(), c.name.clone(), n));
                }
            }
            for e in self.world_entries() {
                let aliases = split_names(&self.world_ext(&e.id).aliases);
                let linked = hash.iter().any(|m| m == &e.title || aliases.contains(m));
                if linked { continue; }
                let n = count_occurrences(&body, &e.title)
                    + aliases.iter().map(|a| count_alias_occurrences(&body, &e.title, a))
                        .sum::<usize>();
                if n > 0 {
                    out.push((sc.title.clone(), "world".into(), e.title.clone(), n));
                }
            }
        }
        out
    }

    /// Hover/click preview card text for an entity.
    pub fn entity_preview(&self, kind: &str, id: &str) -> String {
        match kind {
            "character" => {
                let Some(c) = self.characters().into_iter().find(|c| c.id == id)
                    else { return "人物不存在".into() };
                let ext = self.character_ext(id);
                let stat = self.appearance_stats().into_iter()
                    .find(|s| s.id == id).unwrap_or_default();
                format!("{}（{}）\n别名：{} · 阵营：{} · 家族：{}\n口癖：{} · 说话风格：{}\n目标/动机：{} · 恐惧：{} · 弧线阶段：{}\n出场 {} 场 / {} 次，首出「{}」末出「{}」",
                    c.name, c.identity, c.aliases, ext.faction, ext.family,
                    ext.catchphrase, ext.speech_style,
                    if ext.motivation.is_empty() { &c.goal } else { &ext.motivation },
                    ext.fear, ext.arc_stage,
                    stat.scenes, stat.mentions, stat.first_scene, stat.last_scene)
            }
            "world" => {
                let Some(e) = self.world_entries().into_iter().find(|e| e.id == id)
                    else { return "世界观条目不存在".into() };
                let ext = self.world_ext(id);
                let parent = self.world_entries().into_iter()
                    .find(|p| p.id == ext.parent_id).map(|p| p.title).unwrap_or_default();
                format!("{}（{}）\n别名：{} · 上级：{}\n时间有效性：{} ~ {} · 来源：{}\n{}",
                    e.title, e.category, ext.aliases, parent,
                    ext.valid_from, ext.valid_to, ext.source_url,
                    e.body.chars().take(160).collect::<String>())
            }
            _ => "未知实体类型".into(),
        }
    }

    /// Everything referencing an entity (for delete confirmation).
    pub fn entity_references(&self, kind: &str, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let name = match kind {
            "character" => self.characters().into_iter().find(|c| c.id == id)
                .map(|c| c.name).unwrap_or_default(),
            _ => self.world_entries().into_iter().find(|e| e.id == id)
                .map(|e| e.title).unwrap_or_default(),
        };
        for rel in self.relations() {
            if rel.from_id == id || rel.to_id == id {
                out.push(format!("人物关系：{}（{}）", rel.kind, rel.description));
            }
        }
        for link in self.world_links() {
            if link.from_id == id || link.to_id == id {
                out.push(format!("世界观关联：{}（{}）", link.kind, link.description));
            }
        }
        for item in self.research_items() {
            if item.links.iter().any(|l| l == &format!("{kind}:{id}")) {
                out.push(format!("Research 关联：《{}》", item.title));
            }
        }
        for e in self.world_entries() {
            if self.world_ext(&e.id).parent_id == id {
                out.push(format!("子条目：「{}」以它为父条目", e.title));
            }
        }
        if !name.is_empty() {
            for sc in self.all_scenes() {
                let n = count_occurrences(&self.read_scene_body(&sc.id, "zh"), &name);
                if n > 0 {
                    out.push(format!("正文提及：场景「{}」{} 次", sc.title, n));
                }
            }
        }
        out
    }

    pub fn delete_character_checked(&mut self, id: &str, force: bool) -> Result<()> {
        self.ensure_writable("删除人物")?;
        let refs = self.entity_references("character", id);
        if !force && !refs.is_empty() {
            anyhow::bail!("该人物仍被引用（{} 处）：\n{}\n确认删除（进回收站）请再次点击确认。",
                refs.len(), refs.join("\n"));
        }
        self.delete_character(id)
    }

    pub fn delete_world_checked(&mut self, id: &str, force: bool) -> Result<()> {
        self.ensure_writable("删除世界观条目")?;
        let refs = self.entity_references("world", id);
        if !force && !refs.is_empty() {
            anyhow::bail!("该条目仍被引用（{} 处）：\n{}\n确认删除（进回收站）请再次点击确认。",
                refs.len(), refs.join("\n"));
        }
        self.delete_world_entry(id)
    }

    /// Export the current (filtered) relation/world graph as SVG.
    /// PNG is not produced (no rasteriser dependency) — SVG only,
    /// stated in the UI/README. `layout`: circular / grid / layered.
    pub fn graph_svg(&self, edge_kind: &str, min_weight: i64, query: &str,
                     layout: &str) -> String {
        #[derive(Clone)]
        struct Node { id: String, label: String, kind: String }
        let mut nodes: Vec<Node> = Vec::new();
        for c in self.characters() {
            nodes.push(Node { id: c.id.clone(), label: c.name.clone(), kind: "character".into() });
        }
        for e in self.world_entries() {
            nodes.push(Node { id: e.id.clone(), label: e.title.clone(), kind: "world".into() });
        }
        if !query.trim().is_empty() {
            nodes.retain(|n| n.label.contains(query.trim()));
        }
        let node_ids: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        struct Edge { from: String, to: String, kind: String, weight: i64, directed: bool }
        let mut edges = Vec::new();
        for rel in self.relations() {
            let (weight, direction) = self.relation_meta(&rel.id);
            if weight < min_weight { continue; }
            if !edge_kind.is_empty() && rel.kind != edge_kind { continue; }
            if node_ids.contains(rel.from_id.as_str())
                && node_ids.contains(rel.to_id.as_str()) {
                edges.push(Edge { from: rel.from_id, to: rel.to_id, kind: rel.kind,
                                  weight, directed: direction == "单向" });
            }
        }
        for link in self.world_links() {
            if min_weight > 3 { continue; }
            if !edge_kind.is_empty() && link.kind != edge_kind { continue; }
            if node_ids.contains(link.from_id.as_str())
                && node_ids.contains(link.to_id.as_str()) {
                edges.push(Edge { from: link.from_id, to: link.to_id, kind: link.kind,
                                  weight: 3, directed: false });
            }
        }
        // Keep only nodes touched by an edge when filtering is active,
        // unless that would empty the graph.
        if !edge_kind.is_empty() || min_weight > 1 {
            let touched: HashSet<&str> = edges.iter()
                .flat_map(|e| [e.from.as_str(), e.to.as_str()]).collect();
            if !touched.is_empty() {
                nodes.retain(|n| touched.contains(n.id.as_str()));
            }
        }
        let (w, h) = (960.0f64, 640.0f64);
        let pos: HashMap<String, (f64, f64)> = nodes.iter().enumerate().map(|(i, n)| {
            let p = match layout {
                "grid" => {
                    let cols = (nodes.len() as f64).sqrt().ceil().max(1.0);
                    (80.0 + (i as f64 % cols) * 180.0,
                     80.0 + (i as f64 / cols).floor() * 120.0)
                }
                "layered" => {
                    let col = if n.kind == "character" { 240.0 } else { 720.0 };
                    let row = nodes.iter().take(i + 1)
                        .filter(|x| x.kind == n.kind).count() as f64;
                    (col, 60.0 + row * 72.0)
                }
                _ => {
                    let angle = i as f64 / nodes.len().max(1) as f64
                        * std::f64::consts::TAU;
                    (w / 2.0 + angle.cos() * 340.0, h / 2.0 + angle.sin() * 230.0)
                }
            };
            (n.id.clone(), p)
        }).collect();
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" \
             viewBox=\"0 0 {w} {h}\">\n<rect width=\"100%\" height=\"100%\" fill=\"#17191f\"/>\n\
             <defs><marker id=\"arrow\" markerWidth=\"8\" markerHeight=\"8\" refX=\"7\" refY=\"3\" \
             orient=\"auto\"><path d=\"M0,0 L7,3 L0,6\" fill=\"#8a8f98\"/></marker></defs>\n");
        for e in &edges {
            let (x1, y1) = pos[&e.from];
            let (x2, y2) = pos[&e.to];
            svg.push_str(&format!(
                "<line x1=\"{x1:.0}\" y1=\"{y1:.0}\" x2=\"{x2:.0}\" y2=\"{y2:.0}\" \
                 stroke=\"#5b9bd5\" stroke-width=\"{}\" opacity=\"0.7\"{}/>\n\
                 <text x=\"{:.0}\" y=\"{:.0}\" fill=\"#c9ced6\" font-size=\"11\" \
                 text-anchor=\"middle\">{}·{}</text>\n",
                e.weight, if e.directed { " marker-end=\"url(#arrow)\"" } else { "" },
                (x1 + x2) / 2.0, (y1 + y2) / 2.0 - 4.0,
                xml_escape(&e.kind), e.weight));
        }
        for n in &nodes {
            let (x, y) = pos[&n.id];
            let fill = if n.kind == "character" { "#e0a458" } else { "#4cc38a" };
            svg.push_str(&format!(
                "<circle cx=\"{x:.0}\" cy=\"{y:.0}\" r=\"16\" fill=\"{fill}\"/>\n\
                 <text x=\"{x:.0}\" y=\"{:.0}\" fill=\"#e5e7eb\" font-size=\"13\" \
                 text-anchor=\"middle\">{}</text>\n",
                y + 34.0, xml_escape(&n.label)));
        }
        svg.push_str("</svg>\n");
        svg
    }

    pub fn export_graph_svg(&mut self, edge_kind: &str, min_weight: i64,
                            query: &str, layout: &str) -> Result<PathBuf> {
        self.ensure_writable("导出关系图 SVG")?;
        let svg = self.graph_svg(edge_kind, min_weight, query, layout);
        let path = self.dir.join("Exports").join("relation-graph.svg");
        atomic_write(&path, svg.as_bytes())?;
        Ok(path)
    }

    /// v2.0.0: same graph rasterised to PNG (resvg).
    pub fn export_graph_png(&mut self, edge_kind: &str, min_weight: i64,
                            query: &str, layout: &str) -> Result<PathBuf> {
        self.ensure_writable("导出关系图 PNG")?;
        let svg = self.graph_svg(edge_kind, min_weight, query, layout);
        let png = crate::export::svg_to_png(&svg, 2.0)?;
        let path = self.dir.join("Exports").join("relation-graph.png");
        atomic_write(&path, &png)?;
        Ok(path)
    }
}

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;")
}

// =====================================================================
// R-32 Snapshot version tree / split diff / milestones
// =====================================================================

#[derive(Clone, Debug, Default)]
pub struct Milestone {
    pub id: String,
    pub scope: String, // scene / chapter / book
    pub scope_id: String,
    pub name: String,
    pub note: String,
    pub tags: String,
    pub created_at: i64,
    pub items: usize,
}

#[derive(Clone, Debug, Default)]
pub struct VersionNode {
    pub version_id: String,
    pub scene_id: String,
    pub scene_title: String,
    pub lang: String,
    pub name: String,
    pub note: String,
    pub tags: String,
    pub trigger: String, // 自动 / 手动 / 恢复前 / AI 采纳 / 导入前 / 里程碑
    pub created_at: i64,
    pub words: usize,
    pub word_delta: i64,
}

#[derive(Clone, Debug, Default)]
pub struct BatchSnapshotReport {
    pub done: Vec<String>,
    pub failed: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SnapshotPolicy {
    pub keep_recent: usize,
    pub daily_sparse: bool,
    pub keep_milestones: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiffRow {
    pub kind: char, // ' ' same, '-' removed, '+' added, '~' changed pair
    pub left: String,
    pub right: String,
    /// Word-level segments for '~' rows: (tag, text) tag ' '/'-'/'+'.
    pub left_words: Vec<(char, String)>,
    pub right_words: Vec<(char, String)>,
}

fn classify_trigger(note: &str, stored: &str) -> String {
    if !stored.is_empty() { return stored.to_string(); }
    if note.contains("里程碑") { "里程碑".into() }
    else if note.contains("恢复前") { "恢复前".into() }
    else if note.contains("AI") || note.contains("采纳") { "AI 采纳".into() }
    else if note.contains("导入前") { "导入前".into() }
    else if note.contains("自动") { "自动".into() }
    else { "手动".into() }
}

impl Project {
    pub fn set_version_meta(&mut self, version_id: &str, name: &str, tags: &str,
                            trigger: &str) -> Result<()> {
        self.ensure_writable("保存快照命名/标签")?;
        let n = self.conn.execute(
            "UPDATE scene_versions SET name=?1,tags=?2,trigger_kind=?3 WHERE id=?4",
            params![name.trim(), tags.trim(), trigger.trim(), version_id])?;
        anyhow::ensure!(n == 1, "快照不存在");
        Ok(())
    }

    pub fn version_meta(&self, version_id: &str) -> (String, String, String) {
        self.conn.query_row(
            "SELECT name,tags,trigger_kind FROM scene_versions WHERE id=?1",
            params![version_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .unwrap_or_default()
    }

    /// Force-insert a snapshot even when identical/empty-throttled
    /// (milestones and batch snapshots must not silently skip).
    fn force_snapshot(&mut self, scene_id: &str, lang: &str, note: &str,
                      name: &str, tags: &str, trigger: &str) -> Result<String> {
        self.ensure_writable("保存快照")?;
        let body = self.read_scene_body(scene_id, lang);
        let id = new_id("ver");
        self.conn.execute(
            "INSERT INTO scene_versions(id,scene_id,lang,body,note,created_at,name,tags,trigger_kind) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![id, scene_id, lang, body, note, now_secs(), name, tags, trigger])?;
        Ok(id)
    }

    /// Milestone snapshot for a scene / chapter / whole book.
    pub fn create_milestone(&mut self, scope: &str, scope_id: &str, name: &str,
                            note: &str, tags: &str) -> Result<Milestone> {
        self.ensure_writable("创建里程碑快照")?;
        anyhow::ensure!(!name.trim().is_empty(), "里程碑名称不能为空");
        let scene_ids: Vec<String> = match scope {
            "scene" => vec![scope_id.to_string()],
            "chapter" => self.scenes(scope_id).iter().map(|s| s.id.clone()).collect(),
            "book" => self.all_scenes().iter().map(|s| s.id.clone()).collect(),
            _ => anyhow::bail!("里程碑范围须为 scene/chapter/book"),
        };
        anyhow::ensure!(!scene_ids.is_empty(), "里程碑范围内没有场景");
        let milestone = Milestone {
            id: new_id("mile"), scope: scope.into(), scope_id: scope_id.into(),
            name: name.trim().into(), note: note.into(), tags: tags.into(),
            created_at: now_secs(), items: 0,
        };
        self.conn.execute(
            "INSERT INTO milestones(id,scope,scope_id,name,note,tags,created_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![milestone.id, milestone.scope, milestone.scope_id, milestone.name,
                    milestone.note, milestone.tags, milestone.created_at])?;
        let mut items = 0;
        for scene_id in &scene_ids {
            for lang in ["zh", "en"] {
                if lang == "en" && self.read_scene_body(scene_id, "en").trim().is_empty() {
                    continue;
                }
                let version_id = self.force_snapshot(scene_id, lang,
                    &format!("里程碑「{}」", milestone.name),
                    &milestone.name, &milestone.tags, "里程碑")?;
                let words = count_words(&self.read_scene_body(scene_id, lang)) as i64;
                self.conn.execute(
                    "INSERT INTO milestone_items(milestone_id,scene_id,lang,version_id,words) \
                     VALUES(?1,?2,?3,?4,?5)",
                    params![milestone.id, scene_id, lang, version_id, words])?;
                items += 1;
            }
        }
        self.log_activity(&format!("创建里程碑快照「{}」（{items} 个场景版本）", milestone.name));
        Ok(Milestone { items, ..milestone })
    }

    pub fn milestones(&self) -> Vec<Milestone> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT m.id,m.scope,m.scope_id,m.name,m.note,m.tags,m.created_at,\
             (SELECT COUNT(*) FROM milestone_items i WHERE i.milestone_id=m.id) \
             FROM milestones m ORDER BY m.created_at DESC") else { return Vec::new() };
        let rows = stmt.query_map([], |r| Ok(Milestone {
            id: r.get(0)?, scope: r.get(1)?, scope_id: r.get(2)?, name: r.get(3)?,
            note: r.get(4)?, tags: r.get(5)?, created_at: r.get(6)?,
            items: r.get::<_, i64>(7)? as usize,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn milestone_version_ids(&self) -> HashSet<String> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT version_id FROM milestone_items") else { return HashSet::new() };
        let rows = stmt.query_map([], |r| r.get::<_, String>(0));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => HashSet::new() }
    }

    /// Batch snapshot with progress callback and per-scene failure
    /// collection (retry = call again with the failed ids).
    pub fn batch_snapshot(&mut self, scene_ids: &[String], lang: &str, note: &str,
                          progress: &mut dyn FnMut(usize, usize, &str))
        -> BatchSnapshotReport {
        let mut report = BatchSnapshotReport::default();
        let total = scene_ids.len();
        for (i, scene_id) in scene_ids.iter().enumerate() {
            progress(i, total, scene_id);
            match self.force_snapshot(scene_id, lang, note, "", "", "手动") {
                Ok(_) => report.done.push(scene_id.clone()),
                Err(e) => report.failed.push((scene_id.clone(), format!("{e}"))),
            }
        }
        progress(total, total, "");
        report
    }

    /// Version tree / timeline across the project (or one scene),
    /// newest first, with trigger reason and word-count delta
    /// against the previous snapshot of the same scene+lang.
    pub fn version_tree(&self, scene_id: Option<&str>) -> Vec<VersionNode> {
        let titles: HashMap<String, String> = self.all_scenes().iter()
            .map(|s| (s.id.clone(), s.title.clone())).collect();
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,scene_id,lang,body,note,created_at,name,tags,trigger_kind \
             FROM scene_versions ORDER BY created_at ASC, rowid ASC") else { return Vec::new() };
        let rows = stmt.query_map([], |r| Ok((
            r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
            r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?,
            r.get::<_, String>(6)?, r.get::<_, String>(7)?, r.get::<_, String>(8)?,
        )));
        let Ok(it) = rows else { return Vec::new() };
        let mut prev_words: HashMap<(String, String), usize> = HashMap::new();
        let mut out = Vec::new();
        for row in it.flatten() {
            let (id, sid, lang, body, note, at, name, tags, trigger) = row;
            let words = count_words(&body);
            let key = (sid.clone(), lang.clone());
            let delta = words as i64 - prev_words.get(&key).copied().unwrap_or(words) as i64;
            prev_words.insert(key, words);
            if let Some(want) = scene_id {
                if sid != want { continue; }
            }
            out.push(VersionNode {
                version_id: id, scene_title: titles.get(&sid).cloned().unwrap_or_default(),
                scene_id: sid, lang, name, note: note.clone(), tags,
                trigger: classify_trigger(&note, &trigger),
                created_at: at, words, word_delta: delta,
            });
        }
        out.reverse();
        out
    }

    /// Restore only selected paragraphs (by index) from a snapshot
    /// into the current body. Current body is snapshotted first.
    pub fn restore_version_paragraphs(&mut self, version_id: &str,
                                      para_indices: &[usize]) -> Result<String> {
        self.ensure_writable("逐段恢复快照")?;
        anyhow::ensure!(!para_indices.is_empty(), "请先选择要恢复的段落");
        let (scene_id, lang, snapshot_body): (String, String, String) = self.conn.query_row(
            "SELECT scene_id,lang,body FROM scene_versions WHERE id=?1",
            params![version_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .context("快照不存在")?;
        let snapshot_paras = split_paragraphs(&snapshot_body);
        let current = self.read_scene_body(&scene_id, &lang);
        let _ = self.force_snapshot(&scene_id, &lang, "逐段恢复前自动快照", "", "", "恢复前");
        let mut paras = split_paragraphs(&current);
        for &idx in para_indices {
            let Some(text) = snapshot_paras.get(idx) else {
                anyhow::bail!("快照没有第 {} 段（共 {} 段）", idx + 1, snapshot_paras.len());
            };
            if idx < paras.len() {
                paras[idx] = text.clone();
            } else {
                while paras.len() < idx { paras.push(String::new()); }
                paras.push(text.clone());
            }
        }
        let body = paras.into_iter().filter(|p| !p.trim().is_empty())
            .collect::<Vec<_>>().join("\n\n");
        atomic_write(&self.scene_path(&scene_id, &lang), body.as_bytes())?;
        self.conn.execute("UPDATE scenes SET updated_at=?1 WHERE id=?2",
            params![now_secs(), scene_id])?;
        self.touch();
        Ok(body)
    }

    /// Snapshot cleanup under an explicit policy. Milestone
    /// snapshots are protected when `keep_milestones` is set.
    pub fn snapshot_cleanup_plan(&self, policy: SnapshotPolicy) -> (Vec<String>, u64) {
        let protected = if policy.keep_milestones {
            self.milestone_version_ids()
        } else { HashSet::new() };
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,scene_id,lang,created_at,trigger_kind,\
             LENGTH(CAST(body AS BLOB)) FROM scene_versions \
             ORDER BY scene_id,lang,created_at DESC,rowid DESC") else {
            return (Vec::new(), 0)
        };
        let rows = stmt.query_map([], |r| Ok((
            r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?,
        )));
        let Ok(it) = rows else { return (Vec::new(), 0) };
        let mut keep: HashSet<String> = HashSet::new();
        let mut per_key: HashMap<(String, String), usize> = HashMap::new();
        let mut per_day: HashSet<(String, String, i64)> = HashSet::new();
        let mut all: Vec<(String, i64)> = Vec::new();
        for (id, scene, lang, at, trigger, bytes) in it.flatten() {
            all.push((id.clone(), bytes));
            if protected.contains(&id) || trigger == "里程碑" && policy.keep_milestones {
                keep.insert(id);
                continue;
            }
            let count = per_key.entry((scene.clone(), lang.clone())).or_insert(0);
            *count += 1;
            if *count <= policy.keep_recent {
                keep.insert(id);
            } else if policy.daily_sparse
                && per_day.insert((scene, lang, at / 86_400)) {
                keep.insert(id);
            }
        }
        let mut delete = Vec::new();
        let mut freed = 0u64;
        for (id, bytes) in all {
            if !keep.contains(&id) {
                delete.push(id);
                freed += bytes.max(0) as u64;
            }
        }
        (delete, freed)
    }

    pub fn apply_snapshot_cleanup(&mut self, policy: SnapshotPolicy)
        -> Result<(usize, u64)> {
        self.ensure_writable("清理快照")?;
        let (delete, freed) = self.snapshot_cleanup_plan(policy);
        for id in &delete {
            self.conn.execute("DELETE FROM scene_versions WHERE id=?1", params![id])?;
        }
        Ok((delete.len(), freed))
    }

    /// Export a snapshot package: manifest.json + one Markdown file
    /// per snapshot + checksums. Returns the package directory.
    pub fn export_snapshot_package(&mut self, dest: &Path) -> Result<PathBuf> {
        self.ensure_writable("导出快照包")?;
        anyhow::ensure!(!dest.exists(), "快照包目标已存在，不会覆盖: {}", dest.display());
        std::fs::create_dir_all(dest)?;
        let tree = self.version_tree(None);
        let mut manifest = Vec::new();
        for node in &tree {
            let body: String = self.conn.query_row(
                "SELECT body FROM scene_versions WHERE id=?1",
                params![node.version_id], |r| r.get(0)).unwrap_or_default();
            let file = format!("{}-{}-{}.md", slugify(&node.scene_title),
                node.lang, node.version_id);
            atomic_write(&dest.join(&file), body.as_bytes())?;
            manifest.push(serde_json::json!({
                "version_id": node.version_id, "scene_id": node.scene_id,
                "scene_title": node.scene_title, "lang": node.lang,
                "name": node.name, "note": node.note, "tags": node.tags,
                "trigger": node.trigger, "created_at": node.created_at,
                "words": node.words, "file": file,
                "checksum": checksum_hex(body.as_bytes()),
            }));
        }
        let manifest_json = serde_json::json!({
            "project": self.meta.name, "exported_at": now_secs(),
            "snapshots": manifest,
        });
        atomic_write(&dest.join("manifest.json"),
            serde_json::to_string_pretty(&manifest_json)?.as_bytes())?;
        Ok(dest.to_path_buf())
    }
}

/// Side-by-side split diff with optional ignore-whitespace /
/// ignore-punctuation comparison. Changed line pairs become '~'
/// rows carrying word-level segments.
pub fn split_diff(old: &str, new: &str, ignore_whitespace: bool,
                  ignore_punctuation: bool) -> Vec<DiffRow> {
    let norm = |s: &str| -> String {
        s.chars().filter(|c| {
            !(ignore_whitespace && c.is_whitespace())
                && !(ignore_punctuation && c.is_ascii_punctuation())
                && !(ignore_punctuation && "，。、；：！？「」『』（）【】·—…".contains(*c))
        }).collect()
    };
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let na: Vec<String> = a.iter().map(|l| norm(l)).collect();
    let nb: Vec<String> = b.iter().map(|l| norm(l)).collect();
    // LCS over normalised lines (capped like diff_lines).
    let mut pairs: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    if na.len() * nb.len() > 2_000_000 {
        for i in 0..na.len() { pairs.push((Some(i), None)); }
        for j in 0..nb.len() { pairs.push((None, Some(j))); }
    } else {
        let mut dp = vec![vec![0usize; nb.len() + 1]; na.len() + 1];
        for i in (0..na.len()).rev() {
            for j in (0..nb.len()).rev() {
                dp[i][j] = if na[i] == nb[j] { dp[i + 1][j + 1] + 1 }
                    else { dp[i + 1][j].max(dp[i][j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < na.len() && j < nb.len() {
            if na[i] == nb[j] { pairs.push((Some(i), Some(j))); i += 1; j += 1; }
            else if dp[i + 1][j] >= dp[i][j + 1] { pairs.push((Some(i), None)); i += 1; }
            else { pairs.push((None, Some(j))); j += 1; }
        }
        while i < na.len() { pairs.push((Some(i), None)); i += 1; }
        while j < nb.len() { pairs.push((None, Some(j))); j += 1; }
    }
    // Pair runs of removed/added lines in order into changed
    // pairs with word highlights (leftover lines stay -/+).
    let mut rows: Vec<DiffRow> = Vec::new();
    let mut k = 0;
    while k < pairs.len() {
        match pairs[k] {
            (Some(i), Some(j)) => {
                rows.push(DiffRow {
                    kind: ' ', left: a[i].into(), right: b[j].into(),
                    ..Default::default()
                });
                k += 1;
            }
            _ => {
                let mut removed = Vec::new();
                let mut added = Vec::new();
                while k < pairs.len() {
                    match pairs[k] {
                        (Some(i), None) => { removed.push(i); k += 1; }
                        (None, Some(j)) => { added.push(j); k += 1; }
                        _ => break,
                    }
                }
                let paired = removed.len().min(added.len());
                for n in 0..paired {
                    let (lw, rw) = word_diff(a[removed[n]], b[added[n]]);
                    rows.push(DiffRow {
                        kind: '~', left: a[removed[n]].into(),
                        right: b[added[n]].into(),
                        left_words: lw, right_words: rw,
                    });
                }
                for &i in &removed[paired..] {
                    rows.push(DiffRow { kind: '-', left: a[i].into(),
                                        ..Default::default() });
                }
                for &j in &added[paired..] {
                    rows.push(DiffRow { kind: '+', right: b[j].into(),
                                        ..Default::default() });
                }
            }
        }
    }
    rows
}

/// Word/character-level diff segments for one changed line pair.
/// CJK characters are single tokens; latin runs are words.
pub fn word_diff(old: &str, new: &str) -> (Vec<(char, String)>, Vec<(char, String)>) {
    fn tokens(s: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut word = String::new();
        for c in s.chars() {
            if is_cjk(c) || c.is_whitespace() || c.is_ascii_punctuation() {
                if !word.is_empty() { out.push(std::mem::take(&mut word)); }
                out.push(c.to_string());
            } else {
                word.push(c);
            }
        }
        if !word.is_empty() { out.push(word); }
        out
    }
    let a = tokens(old);
    let b = tokens(new);
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if a[i] == b[j] { dp[i + 1][j + 1] + 1 }
                else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            left.push((' ', a[i].clone())); right.push((' ', b[j].clone()));
            i += 1; j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            left.push(('-', a[i].clone())); i += 1;
        } else {
            right.push(('+', b[j].clone())); j += 1;
        }
    }
    while i < a.len() { left.push(('-', a[i].clone())); i += 1; }
    while j < b.len() { right.push(('+', b[j].clone())); j += 1; }
    (left, right)
}

/// Row indices that differ (for 上一处/下一处 navigation).
pub fn diff_positions(rows: &[DiffRow]) -> Vec<usize> {
    rows.iter().enumerate().filter(|(_, r)| r.kind != ' ').map(|(i, _)| i).collect()
}

// =====================================================================
// R-34 Git / Restic completion (project-side helpers; CLI in tools/)
// =====================================================================

pub const RECOMMENDED_GITIGNORE: &str = "\
# Novel Studio 推荐忽略项（运行缓存与备份不进 Git 历史）
Exports/
backups/
*.db-wal
*.db-shm
*.db-journal
.novel-studio.lock
.novel-studio.lock.taken-over-*
.*.tmp-*
";

impl Project {
    /// Merge the recommended .gitignore lines into the project
    /// (existing user lines are kept). Returns what was added.
    pub fn ensure_recommended_gitignore(&mut self) -> Result<String> {
        self.ensure_writable("生成推荐 .gitignore")?;
        let path = self.dir.join(".gitignore");
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        let mut added = Vec::new();
        let mut out = existing.clone();
        if !out.is_empty() && !out.ends_with('\n') { out.push('\n'); }
        for line in RECOMMENDED_GITIGNORE.lines() {
            if line.starts_with('#') || line.trim().is_empty() { continue; }
            if !existing.lines().any(|l| l.trim() == line.trim()) {
                out.push_str(line);
                out.push('\n');
                added.push(line);
            }
        }
        if added.is_empty() {
            return Ok(".gitignore 已包含全部推荐忽略项".into());
        }
        atomic_write(&path, out.as_bytes())?;
        Ok(format!(".gitignore 已补齐推荐忽略项：{}", added.join("、")))
    }

    /// Commit-message template with project name / date / words /
    /// scene count filled in.
    pub fn git_commit_template(&self) -> String {
        let scenes = self.all_scenes();
        let words: usize = scenes.iter()
            .map(|s| count_words(&self.read_scene_body(&s.id, "zh"))).sum();
        format!("《{}》{} · {} 字 · {} 场景",
            self.meta.name, &format_time(now_secs())[..10], words, scenes.len())
    }

    pub fn restic_record_result(&mut self, ok: bool, message: &str) {
        if self.is_read_only() { return; }
        let key = if ok { "restic_last_success" } else { "restic_last_error" };
        let value = format!("{} {}", now_secs(), message);
        let _ = self.project_config_set(key, &value);
        if ok {
            let _ = self.project_config_set("restic_last_error", "");
        }
    }

    /// (last success (at,msg), last error (at,msg))
    pub fn restic_last(&self) -> (Option<(i64, String)>, Option<(i64, String)>) {
        let parse = |key: &str| {
            self.project_config_get(key).and_then(|v| {
                let (at, msg) = v.split_once(' ')?;
                Some((at.parse::<i64>().ok()?, msg.to_string()))
            })
        };
        (parse("restic_last_success"), parse("restic_last_error"))
    }
}

/// Checksum comparison between a source tree and an isolated
/// restore tree (Restic restore verification). Only files present
/// in the source are checked; extra restored files are counted.
#[derive(Clone, Debug, Default)]
pub struct VerifyReport {
    pub checked: usize,
    pub matched: usize,
    pub mismatched: Vec<String>,
    pub missing: Vec<String>,
    pub extra: usize,
}

impl VerifyReport {
    pub fn summary(&self) -> String {
        format!("校验 {} 个文件：一致 {}，不一致 {}，缺失 {}，恢复目录多出 {} 个文件{}",
            self.checked, self.matched, self.mismatched.len(),
            self.missing.len(), self.extra,
            if self.mismatched.is_empty() && self.missing.is_empty() {
                "（全部一致）"
            } else { "" })
    }
}

fn collect_files(base: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().map(|n| n == ".git").unwrap_or(false) { continue; }
                collect_files(base, &p, out);
            } else if let Ok(rel) = p.strip_prefix(base) {
                out.push(rel.to_path_buf());
            }
        }
    }
}

pub fn verify_restore_tree(source: &Path, restored: &Path) -> VerifyReport {
    let mut src_files = Vec::new();
    collect_files(source, source, &mut src_files);
    let mut dst_files = Vec::new();
    collect_files(restored, restored, &mut dst_files);
    let dst_set: HashSet<PathBuf> = dst_files.iter().cloned().collect();
    let src_set: HashSet<PathBuf> = src_files.iter().cloned().collect();
    let mut report = VerifyReport {
        extra: dst_set.difference(&src_set).count(),
        ..Default::default()
    };
    for rel in &src_files {
        // SQLite sidecars / lock legitimately differ after restore.
        let name = rel.file_name().map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.ends_with("-wal") || name.ends_with("-shm")
            || name == ".novel-studio.lock" {
            continue;
        }
        report.checked += 1;
        let dst = restored.join(rel);
        if !dst.exists() {
            report.missing.push(rel.display().to_string());
            continue;
        }
        let a = std::fs::read(source.join(rel)).unwrap_or_default();
        let b = std::fs::read(&dst).unwrap_or_default();
        if checksum_hex(&a) == checksum_hex(&b) {
            report.matched += 1;
        } else {
            report.mismatched.push(rel.display().to_string());
        }
    }
    report
}

// =====================================================================
// R-36 Onboarding / help / changelog
// =====================================================================

/// First-launch onboarding state, stored in the data root
/// (`onboarding.json`), independent of any project.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Onboarding {
    #[serde(default)] pub done: bool,
    #[serde(default)] pub skipped: bool,
    #[serde(default)] pub step: usize,
    #[serde(default)] pub writing_type: String, // 小说 / 双语小说 / 剧本
    #[serde(default)] pub backup_dir: String,
    #[serde(default)] pub ai_configured: bool,
    #[serde(default)] pub seen_version: String,
    #[serde(default)] pub tour: HashMap<String, bool>,
}

impl Default for Onboarding {
    fn default() -> Self {
        Self {
            done: false, skipped: false, step: 0, writing_type: String::new(),
            backup_dir: String::new(), ai_configured: false,
            seen_version: String::new(), tour: HashMap::new(),
        }
    }
}

pub fn onboarding_path(root: &Path) -> PathBuf { root.join("onboarding.json") }

pub fn onboarding_load(root: &Path) -> Onboarding {
    std::fs::read_to_string(onboarding_path(root))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn onboarding_save(root: &Path, state: &Onboarding) -> Result<()> {
    std::fs::create_dir_all(root)?;
    atomic_write(&onboarding_path(root), serde_json::to_string_pretty(state)?.as_bytes())
}

/// Sample-project feature tour tasks (《雾港来信》导览清单).
pub fn tour_tasks() -> Vec<(&'static str, &'static str)> {
    vec![
        ("open-board", "打开 Plot 看板 / Corkboard 软木板看场景卡"),
        ("run-check", "在检查中心运行一次检查并点开一条问题"),
        ("view-diff", "打开版本历史（快照）并排对比一处差异"),
        ("beat-board", "在 Plot 页打开 Beat Board，应用一个故事结构模板"),
        ("research", "在 Knowledge 页给 Research 添加一条笔记并插入 @research 引用"),
        ("export-pdf", "编译 / 导出一次 PDF 到 Exports/"),
        ("snapshot", "给当前场景打一个里程碑快照"),
        ("backup", "在 Settings 查看 Git / Restic 状态并生成推荐 .gitignore"),
    ]
}

/// Context help per module (应用内帮助「?」入口).
pub fn module_help(module: &str) -> (&'static str, &'static str) {
    match module {
        "dashboard" => ("Dashboard 总览",
            "项目总览、字数统计、最近活动与新手引导/导览清单。模板库与报告中心也在这里。"),
        "manuscript" => ("Manuscript 手稿",
            "章节/场景正文编辑（Markdown 本地保存、自动保存）。选区浮条/右键 AI 润色·扩写·查一致性、段落旁 AI 续写均在场景内就地确认；版本历史（快照）可并排对比、逐段恢复。"),
        "characters" => ("Characters 人物",
            "人物卡、关系图与关系矩阵。别名会自动归并出场统计；删除被引用的人物前会列出引用并要求确认。"),
        "world" => ("World 世界观",
            "设定条目、层级分类、别名/同义词、地图热点与时间有效性。图谱可筛选并导出 SVG。"),
        "plot" => ("Plot 情节",
            "看板/Corkboard/Outliner/依赖图，外加 Beat Board 自由节拍板与 Story Map 故事地图、结构重组预览（批量移动/合并/拆分，可撤销）。"),
        "timeline" => ("Timeline 时间线",
            "故事时间与创建时间双字段、泳道与冲突检查（只报告不改稿）。"),
        "knowledge" => ("Knowledge 知识库",
            "术语表、Research 研究资料（笔记/图片/PDF/网页快照，默认不进编译）、跨项目 Scrapbook 与 RAG 检索索引。"),
        "ai" => ("AI Assistant",
            "模型管理与生成历史总览。日常写作 AI 在 Manuscript 场景内（选区浮条/右键润色·扩写·查一致性、段落旁续写），上下文自动组装明示；建议必须经就地 Diff 确认，未经确认不改原稿。"),
        "workbench" => ("Workbench 编辑工作台",
            "修订模式、批注线程、项目查找替换、检查中心与目标热力图。检查只报告，不自动改稿。"),
        "professional" => ("Professional 专业化",
            "多时间线/世界线、剧本模式（Element 状态机/Format Assistant/制作报表）、多语言与术语互操作、无障碍与自动更新提醒。修复与互转都需确认，检查只报告。"),
        "settings" => ("Settings 设置",
            "主题、编译/导出预设、Git 与 Restic 备份（密码不落盘）、快捷键、帮助与更新日志。"),
        _ => ("帮助", "离线帮助文档 docs/HELP.md 随包分发；快捷键速查按 ? 或 Ctrl+/ 打开。"),
    }
}

/// Turn a raw error into (可能原因, 下一步) guidance.
pub fn error_help(error: &str) -> (String, String) {
    let e = error.to_lowercase();
    if e.contains("只读") || e.contains("read-only") || e.contains("项目锁") {
        ("项目正被另一实例持有项目锁，本窗口以只读模式打开".into(),
         "关闭另一实例后以读写模式重新打开，或在锁提示中选择「打开副本」".into())
    } else if e.contains("database is locked") || e.contains("数据库正被") {
        ("另一实例正在写入同一项目数据库".into(),
         "确认没有其他 Novel Studio 正在写入，稍后重试；原数据未被修改".into())
    } else if e.contains("restic") && (e.contains("未安装") || e.contains("无法执行")) {
        ("系统未安装 restic".into(),
         "在 Settings 的 Restic 面板一键复制安装命令，安装后重试（应用不会偷偷装软件）".into())
    } else if e.contains("git") && e.contains("未安装") {
        ("系统未安装 git".into(), "运行 sudo apt install git 后重试".into())
    } else if e.contains("冲突") || e.contains("conflict") {
        ("Git 工作区存在合并冲突".into(),
         "按 Settings 的 Git 冲突指引处理：先提交或暂存本地修改，再拉取并逐文件解决冲突标记".into())
    } else if e.contains("pdf") {
        ("PDF 加密、为扫描图片或文本提取不受支持".into(),
         "原 PDF 未修改；可用外部阅读器打开 Research/files/ 中的副本，或把关键页摘录为笔记".into())
    } else if e.contains("抓取") || e.contains("curl") {
        ("网络不可达或目标站点拒绝抓取".into(),
         "检查网络/URL 后重试，或改用「保存链接」只保存 URL 与摘要".into())
    } else if e.contains("权限") || e.contains("permission") {
        ("目标目录无写权限".into(),
         "换一个可写目录，或检查数据根目录权限（NOVEL_STUDIO_HOME）".into())
    } else if e.contains("ollama") || e.contains("模型") {
        ("本地 Ollama 未运行或模型未下载".into(),
         "启动 Ollama 并拉取模型后在 AI 页重新检测；写作/检查/导出不依赖 AI".into())
    } else {
        ("未知错误（详情见诊断信息）".into(),
         "复制诊断信息后重试；若反复出现，先用项目备份包恢复为新项目验证数据完好".into())
    }
}

pub fn diagnostic_text(version: &str, root: &Path, project_dir: Option<&Path>,
                       error: &str) -> String {
    let (cause, next) = error_help(error);
    format!(
        "Novel Studio {version} 诊断信息\n数据根目录：{}\n项目目录：{}\n错误：{error}\n可能原因：{cause}\n下一步：{next}\n时间：{}",
        root.display(),
        project_dir.map(|p| p.display().to_string()).unwrap_or_else(|| "（未打开项目）".into()),
        format_time(now_secs()))
}

/// Bundled changelog (CHANGELOG.md at repo root, shipped in both
/// packages and shown in Settings).
pub fn changelog_text() -> &'static str {
    include_str!("../../CHANGELOG.md")
}

/// Latest changelog section (for the post-update notice).
pub fn changelog_latest() -> String {
    let text = changelog_text();
    let mut sections = text.split("\n## ");
    let _head = sections.next();
    match sections.next() {
        Some(first) => format!("## {}", first.trim()),
        None => text.trim().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_project(tag: &str) -> (PathBuf, Project) {
        let root = temp_root(tag);
        let mut p = Project::create(&root, "补轮测试书", "", "中文", 0).unwrap();
        let ch1 = p.add_chapter("第一章").unwrap();
        let ch2 = p.add_chapter("第二章").unwrap();
        let s1 = p.add_scene(&ch1.id, "抵达").unwrap();
        let s2 = p.add_scene(&ch1.id, "灯塔").unwrap();
        let s3 = p.add_scene(&ch2.id, "来信").unwrap();
        p.write_scene_body(&s1.id, "zh", "林晚舟抵达雾港。\n\n晚舟数了船票。").unwrap();
        p.write_scene_body(&s1.id, "en", "Lin arrives.\n\nShe counts tickets.").unwrap();
        p.write_scene_body(&s2.id, "zh", "灯塔的光一明一灭，林晚舟望着海。").unwrap();
        p.write_scene_body(&s3.id, "zh", "第七封信到了。").unwrap();
        (root, p)
    }

    fn make_pdf(pages: &[&str]) -> Vec<u8> {
        // Minimal uncompressed PDF with one content stream per page.
        let mut pdf = String::from("%PDF-1.4\n");
        for (i, text) in pages.iter().enumerate() {
            pdf.push_str(&format!(
                "{} 0 obj<</Type/Page>>endobj\n", i + 1));
            let stream = format!("BT /F1 12 Tf 72 720 Td ({}) Tj ET", text);
            pdf.push_str(&format!(
                "{} 0 obj<</Length {}>>stream\n{}\nendstream endobj\n",
                i + 10, stream.len(), stream));
        }
        pdf.push_str("trailer<</Root 1 0 R>>\n%%EOF");
        pdf.into_bytes()
    }

        #[test]
    fn material_canvas_highlight_links_and_journey() {
        let (_root, mut p) = sample_project("sup-canvas");
        let mut note = p.add_research_note("雾港志", "灯塔三闪，雾笛长鸣。").unwrap();
        note.tags = "雾港,灯塔".into();
        p.save_research_item(&mut note).unwrap();
        // Cards + tag database view model.
        let cards = p.material_cards();
        assert!(cards.iter().any(|c| c.title == "雾港志"
            && c.tags == vec!["雾港".to_string(), "灯塔".to_string()]));
        // Highlight-to-card keeps attribution, source untouched.
        let card = p.highlight_to_card(&note.id, None, "灯塔三闪").unwrap();
        assert!(card.body.contains("摘自《雾港志》"));
        assert!(card.tags.contains("摘录"));
        assert_eq!(p.research_item(&note.id).unwrap().body, "灯塔三闪，雾笛长鸣。");
        assert!(p.highlight_to_card(&note.id, None, "  ").is_err());
        // Bidirectional link toggle + reverse lookup.
        let scene_id = p.all_scenes()[0].id.clone();
        let link = format!("scene:{scene_id}");
        assert_eq!(p.toggle_research_link(&card.id, &link).unwrap(), vec![link.clone()]);
        let cards = p.material_cards();
        assert_eq!(crate::canvas::cards_for_entity(&cards, &link).len(), 1);
        assert!(p.toggle_research_link(&card.id, &link).unwrap().is_empty());
        assert!(p.toggle_research_link(&card.id, "bogus:x").is_err());
        // Journey: structure events exist, read-only, sorted.
        let events = p.journey_events();
        assert!(events.iter().any(|e| e.target_kind == "scene"));
        assert!(events.windows(2).all(|w| w[0].at <= w[1].at));
    }

#[test]
    fn research_pdf_excerpt_bookmark_and_compile_exclusion() {
        let (root, mut p) = sample_project("sup-research");
        let pdf_path = root.join("资料.pdf");
        let original = make_pdf(&["Harbor fog history page one",
                                   "Lighthouse keeper records"]);
        std::fs::write(&pdf_path, &original).unwrap();
        let item = p.import_research_file(&pdf_path).unwrap();
        assert_eq!(item.kind, "pdf");
        // Original untouched, copy inside project.
        assert_eq!(std::fs::read(&pdf_path).unwrap(), original);
        assert!(p.dir.join(&item.path).exists());
        let pages = p.research_pdf_pages(&item.id);
        assert_eq!(pages.len(), 2);
        assert!(pages[0].contains("Harbor fog"));
        // Bookmark + excerpt keeps page number.
        p.add_research_bookmark(&item.id, 2, "守夜人").unwrap();
        assert_eq!(p.research_bookmarks(&item.id)[0].page, 2);
        let excerpt = p.research_excerpt_to_note(&item.id, 2, &pages[1]).unwrap();
        assert!(excerpt.body.contains("第 2 页"));
        assert!(excerpt.body.contains("Lighthouse keeper"));
        // Compile exclusion by default; explicit opt-in appends.
        let doc = p.assemble_book();
        let text: String = doc.chapters.iter()
            .flat_map(|c| c.blocks.iter().map(|b| b.plain_text()))
            .collect::<Vec<_>>().join("\n");
        assert!(!text.contains("Harbor fog"), "Research 默认不进编译");
        p.set_research_compile_include(&excerpt.id, true).unwrap();
        let doc = p.assemble_book();
        let text: String = doc.chapters.iter()
            .flat_map(|c| c.blocks.iter().map(|b| b.plain_text()))
            .collect::<Vec<_>>().join("\n");
        assert!(text.contains("Lighthouse keeper"), "显式加入才进编译附录");
        // @research reference insert + recognition + unresolved.
        let scene = p.all_scenes()[0].id.clone();
        let reference = p.insert_research_ref(&scene, "zh", &excerpt.id).unwrap();
        assert!(reference.starts_with("@research/"));
        assert!(p.read_scene_body(&scene, "zh").contains(&reference));
        assert!(p.unresolved_research_refs().is_empty());
        p.write_scene_body(&scene, "zh", "正文 @research/不存在的资料 。").unwrap();
        assert_eq!(p.unresolved_research_refs().len(), 1);
        // RAG context can include Research.
        let hits = p.lexical_search_scoped("Lighthouse",
            10, &SearchScope { include_research: true, ..Default::default() });
        assert!(hits.iter().any(|h| h.kind == "research"));
        let hits = p.lexical_search_scoped("Lighthouse",
            10, &SearchScope::default());
        assert!(!hits.iter().any(|h| h.kind == "research"));
        assert!(p.embed_documents().iter().any(|d| d.kind == "research"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn web_snapshot_and_scrapbook_cross_project() {
        let (root, mut p) = sample_project("sup-scrap");
        let item = p.save_web_snapshot("https://example.com/fog",
            "<html><head><title>雾港史</title><style>x</style></head>\
             <body><h1>雾港</h1><p>三年大雾。</p><script>bad()</script></body></html>")
            .unwrap();
        assert_eq!(item.kind, "snapshot");
        assert_eq!(item.title, "雾港史");
        assert!(item.body.contains("来源 URL：https://example.com/fog"));
        assert!(item.body.contains("三年大雾"));
        assert!(!item.body.contains("bad()"));
        assert!(p.dir.join(&item.path).exists());
        // Fetch failure is honest (invalid host via curl, or no curl).
        assert!(p.fetch_web_snapshot("https://invalid.invalid.example/x").is_err());
        assert!(p.fetch_web_snapshot("ftp://x").is_err());
        // Scrapbook lives in data root, survives project deletion.
        let scrap = scrapbook_add(&root, ScrapItem {
            kind: "template".into(), title: "人物模板".into(),
            body: "姓名/口癖/恐惧".into(), ..Default::default()
        }).unwrap();
        let proj_dir = p.dir.clone();
        drop(p);
        std::fs::remove_dir_all(&proj_dir).unwrap();
        assert_eq!(scrapbook_items(&root).len(), 1);
        // And can be copied into a fresh project.
        let mut p2 = Project::create(&root, "新书", "", "中文", 0).unwrap();
        let imported = p2.research_from_scrapbook(&root, &scrap.id).unwrap();
        assert_eq!(imported.title, "人物模板");
        scrapbook_delete(&root, &scrap.id).unwrap();
        assert!(scrapbook_items(&root).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn beat_template_links_and_assignment() {
        let (root, mut p) = sample_project("sup-beat");
        let (beats, chapters) = p.apply_story_template("three-act", true).unwrap();
        assert_eq!(beats, 8);
        assert_eq!(chapters, 3);
        let stats = p.story_map_stats();
        assert_eq!(stats.len(), 3);
        assert!(stats[0].target_words > 0);
        assert_eq!(stats[0].actual_scenes, 0);
        // Assign a scene -> stats + completion update.
        let beat = p.beats()[0].clone();
        let scene = p.all_scenes()[0].clone();
        p.assign_beat_scene(&beat.id, &scene.id, true).unwrap();
        assert_eq!(p.scene_beat_ids(&scene.id), vec![beat.id.clone()]);
        let stats = p.story_map_stats();
        assert_eq!(stats[0].actual_scenes, 1);
        assert!(stats[0].actual_words > 0);
        assert_eq!(stats[0].done_beats, 1);
        // Flow line mirrors into scene_deps once both sides assigned.
        let beat2 = p.beats()[1].clone();
        let scene2 = p.all_scenes()[1].clone();
        p.assign_beat_scene(&beat2.id, &scene2.id, true).unwrap();
        p.add_beat_link(&beat.id, &beat2.id, "因果", "抵达导致登塔").unwrap();
        assert!(p.scene_deps().iter().any(|d|
            d.from_scene == scene.id && d.to_scene == scene2.id && d.kind == "因果"));
        // Delete with links requires confirmation; merge moves links.
        assert!(p.delete_beat(&beat2.id, false).is_err());
        let msg = p.merge_beats(&beat.id, &beat2.id).unwrap();
        assert!(msg.contains("已合并"));
        assert!(!p.beats().iter().any(|b| b.id == beat2.id));
        assert!(p.beat_scene_ids(&beat.id).contains(&scene2.id));
        // Beat -> scene generation.
        let beat3 = p.beats().into_iter().find(|b| b.id != beat.id).unwrap();
        let generated = p.beat_to_scene(&beat3.id, "").unwrap();
        assert_eq!(generated.title, beat3.title);
        assert!(p.beat_scene_ids(&beat3.id).contains(&generated.id));
        // Move persists.
        p.move_beat(&beat.id, 333.0, 222.0).unwrap();
        let moved = p.beats().into_iter().find(|b| b.id == beat.id).unwrap();
        assert_eq!((moved.x, moved.y), (333.0, 222.0));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn structure_preview_undo_redo_ids_unchanged() {
        let (root, mut p) = sample_project("sup-struct");
        let chapters = p.chapters();
        let scenes_before: Vec<String> = p.all_scenes().iter()
            .map(|s| s.id.clone()).collect();
        let zh_before: Vec<String> = scenes_before.iter()
            .map(|id| p.read_scene_body(id, "zh")).collect();
        let en_before: Vec<String> = scenes_before.iter()
            .map(|id| p.read_scene_body(id, "en")).collect();
        // Preview then batch-move first scene to chapter 2.
        let preview = p.preview_move_scenes(
            &[scenes_before[0].clone()], &chapters[1].id, 0);
        assert_eq!(preview.affected_scenes, 1);
        assert!(preview.export_order_after[0].contains("灯塔")
            || preview.export_order_after.iter()
                .any(|t| t.starts_with("第二章/抵达")));
        p.apply_move_scenes(&[scenes_before[0].clone()], &chapters[1].id, 0).unwrap();
        assert_eq!(p.all_scenes()[0].title, "灯塔");
        // Undo restores order, ids and bilingual bodies byte-identical.
        p.undo_structure_op().unwrap();
        assert_eq!(p.all_scenes().iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
                   scenes_before);
        for (i, id) in scenes_before.iter().enumerate() {
            assert_eq!(p.read_scene_body(id, "zh"), zh_before[i]);
            assert_eq!(p.read_scene_body(id, "en"), en_before[i]);
        }
        // Redo re-applies.
        p.redo_structure_op().unwrap();
        assert_eq!(p.all_scenes()[0].title, "灯塔");
        p.undo_structure_op().unwrap();
        // Merge + undo recreates chapter with same id.
        let ch2_id = chapters[1].id.clone();
        p.merge_chapters(&ch2_id, &chapters[0].id).unwrap();
        assert_eq!(p.chapters().len(), 1);
        assert_eq!(p.all_scenes().len(), 3);
        p.undo_structure_op().unwrap();
        assert!(p.chapters().iter().any(|c| c.id == ch2_id));
        assert_eq!(p.scenes(&ch2_id).len(), 1);
        // Split + copy-as-template + undo both.
        let (new_ch, _) = p.split_chapter(&chapters[0].id,
            &[scenes_before[1].clone()], "插章").unwrap();
        assert_eq!(p.scenes(&new_ch.id).len(), 1);
        p.undo_structure_op().unwrap();
        assert!(!p.chapters().iter().any(|c| c.id == new_ch.id));
        let (tpl_ch, _) = p.copy_chapter_as_template(&chapters[0].id, "模板章").unwrap();
        assert_eq!(p.scenes(&tpl_ch.id).len(), 2);
        let copy_id = p.scenes(&tpl_ch.id)[0].id.clone();
        assert_ne!(copy_id, scenes_before[0]);
        assert_eq!(p.read_scene_body(&copy_id, "zh"), zh_before[0]);
        p.undo_structure_op().unwrap();
        assert!(!p.chapters().iter().any(|c| c.id == tpl_ch.id));
        assert_eq!(p.all_scenes().len(), 3);
        // Post-check reports (missing POV archive) without editing.
        let mut sc = p.all_scenes()[0].clone();
        sc.pov = "无名氏".into();
        p.update_scene_meta(&sc).unwrap();
        let issues = p.structure_post_check();
        assert!(issues.iter().any(|i| i.contains("出场缺失")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn entity_alias_matrix_and_delete_guard() {
        let (root, mut p) = sample_project("sup-entity");
        let mut lin = Character {
            name: "林晚舟".into(), aliases: "晚舟".into(), ..Default::default()
        };
        p.save_character(&mut lin).unwrap();
        let mut keeper = Character {
            name: "守夜人".into(), aliases: "晚舟".into(), ..Default::default()
        };
        p.save_character(&mut keeper).unwrap();
        // Ambiguous alias detected.
        assert!(p.ambiguous_aliases().iter().any(|(a, _)| a == "晚舟"));
        assert_eq!(p.resolve_alias("晚舟").len(), 2);
        // Alias-merged stats: scene1 林晚舟 + 晚舟(alias) = 2,
        // scene2 林晚舟 = 1 -> 3 mentions, 2 scenes.
        let stat = p.appearance_stats().into_iter()
            .find(|s| s.id == lin.id).unwrap();
        assert_eq!(stat.mentions, 3);
        assert_eq!(stat.scenes, 2);
        assert_eq!(stat.first_scene, "抵达");
        assert_eq!(stat.last_scene, "灯塔");
        // Matrices.
        let (headers, rows) = p.appearance_matrix();
        assert_eq!(headers.len(), 2);
        let lin_row = rows.iter().find(|(n, _)| n == "林晚舟").unwrap();
        assert_eq!(lin_row.1, vec![3, 0]);
        let rel = p.add_relation(&lin.id, &keeper.id, "亦师亦友", "").unwrap();
        p.set_relation_meta(&rel.id, 5, "单向").unwrap();
        let (names, rel_rows) = p.relation_matrix();
        let i = names.iter().position(|n| n == "林晚舟").unwrap();
        let j = names.iter().position(|n| n == "守夜人").unwrap();
        assert_eq!(rel_rows[i].1[j], "亦师亦友·5");
        assert_eq!(rel_rows[j].1[i], "", "单向关系只填一格");
        // Ext fields + preview + unlinked mentions.
        p.save_character_ext(&lin.id, &CharacterExt {
            catchphrase: "啧".into(), faction: "雾港船队".into(),
            ..Default::default()
        }).unwrap();
        assert!(p.entity_preview("character", &lin.id).contains("啧"));
        assert!(p.unlinked_mentions().iter()
            .any(|(s, _k, n, _c)| s == "抵达" && n == "林晚舟"));
        // World ext aliases + hotspot + hierarchy.
        let mut harbor = WorldEntry {
            category: "Geography 地理".into(), title: "雾港".into(),
            body: "终年有雾。".into(), ..Default::default()
        };
        p.save_world_entry(&mut harbor).unwrap();
        p.save_world_ext(&harbor.id, &WorldExt {
            aliases: "雾之港".into(), valid_from: "雾历元年".into(),
            ..Default::default()
        }).unwrap();
        let mut hot = MapHotspot {
            world_id: harbor.id.clone(), label: "码头".into(),
            x: 0.35, y: 0.6, linked_world_id: harbor.id.clone(),
            ..Default::default()
        };
        p.add_map_hotspot(&mut hot).unwrap();
        assert_eq!(p.map_hotspots(&harbor.id).len(), 1);
        // SVG export honours filter/weight/layout.
        let svg = p.graph_svg("", 1, "", "circular");
        assert!(svg.contains("<svg") && svg.contains("林晚舟"));
        let svg = p.graph_svg("不存在的类型", 1, "", "grid");
        assert!(!svg.contains("亦师亦友"));
        let path = p.export_graph_svg("", 1, "", "layered").unwrap();
        assert!(path.exists());
        // Delete guard lists references, force deletes to trash.
        assert!(p.delete_character_checked(&lin.id, false).is_err());
        assert!(!p.entity_references("character", &lin.id).is_empty());
        p.delete_character_checked(&lin.id, true).unwrap();
        assert!(!p.characters().iter().any(|c| c.id == lin.id));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn milestone_split_diff_partial_restore_and_cleanup() {
        let (root, mut p) = sample_project("sup-snap");
        let scene = p.all_scenes()[0].clone();
        let milestone = p.create_milestone("book", "", "投稿前", "", "定稿").unwrap();
        assert!(milestone.items >= 3);
        assert_eq!(p.milestones().len(), 1);
        // Batch snapshot with progress.
        let ids: Vec<String> = p.all_scenes().iter().map(|s| s.id.clone()).collect();
        let mut seen = Vec::new();
        let report = p.batch_snapshot(&ids, "zh", "批量", &mut |d, t, _| seen.push((d, t)));
        assert_eq!(report.done.len(), 3);
        assert!(report.failed.is_empty());
        assert_eq!(seen.last(), Some(&(3, 3)));
        let bad = p.batch_snapshot(&["sc-missing".into()], "zh", "x", &mut |_, _, _| {});
        assert_eq!(bad.done.len(), 1, "force snapshot of missing scene still records");
        // Split diff: word highlight + ignore options + navigation.
        let rows = split_diff("雾港的船票 三张\n第二行。", "雾港的船票 四张\n第二行！",
            false, false);
        assert!(rows.iter().any(|r| r.kind == '~'
            && r.left_words.iter().any(|(tag, w)| *tag == '-' && w.contains('三'))));
        assert_eq!(diff_positions(&rows).len(), 2);
        let rows = split_diff("第二行。", "第二行！", false, true);
        assert!(rows.iter().all(|r| r.kind == ' '), "忽略标点后无差异");
        let rows = split_diff("a b", "ab", true, false);
        assert!(rows.iter().all(|r| r.kind == ' '), "忽略空白后无差异");
        // Partial restore: only paragraph 2 from milestone snapshot.
        let version_id = p.version_tree(Some(&scene.id)).into_iter()
            .find(|n| n.trigger == "里程碑" && n.lang == "zh").unwrap().version_id;
        p.write_scene_body(&scene.id, "zh", "全新的第一段。\n\n被改掉的第二段。").unwrap();
        let body = p.restore_version_paragraphs(&version_id, &[1]).unwrap();
        assert!(body.contains("全新的第一段"));
        assert!(body.contains("晚舟数了船票"));
        // Version tree carries trigger + word delta.
        let tree = p.version_tree(Some(&scene.id));
        assert!(tree.iter().any(|n| n.trigger == "恢复前"));
        assert!(tree.iter().any(|n| n.trigger == "里程碑" && n.name == "投稿前"));
        // Cleanup keeps milestones.
        for i in 0..6 {
            p.write_scene_body(&scene.id, "zh", &format!("第{i}稿内容填充。")).unwrap();
            let _ = p.snapshot_scene(&scene.id, "zh", "手动");
        }
        let policy = SnapshotPolicy { keep_recent: 1, daily_sparse: false,
                                      keep_milestones: true };
        let (delete, _freed) = p.snapshot_cleanup_plan(policy);
        let protected = p.milestone_version_ids();
        assert!(delete.iter().all(|id| !protected.contains(id)));
        let (deleted, _) = p.apply_snapshot_cleanup(policy).unwrap();
        assert_eq!(deleted, delete.len());
        assert!(p.version_tree(Some(&scene.id)).iter()
            .any(|n| n.trigger == "里程碑"));
        // Snapshot package export with manifest + checksums.
        let dest = root.join("snap-pkg");
        p.export_snapshot_package(&dest).unwrap();
        let manifest = std::fs::read_to_string(dest.join("manifest.json")).unwrap();
        assert!(manifest.contains("checksum"));
        assert!(p.export_snapshot_package(&dest).is_err(), "不覆盖已有快照包");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn git_template_gitignore_and_restic_state() {
        let (root, mut p) = sample_project("sup-tools");
        let template = p.git_commit_template();
        assert!(template.contains("补轮测试书"));
        assert!(template.contains("3 场景"));
        let msg = p.ensure_recommended_gitignore().unwrap();
        assert!(msg.contains("已补齐"));
        let ignore = std::fs::read_to_string(p.dir.join(".gitignore")).unwrap();
        assert!(ignore.contains("*.db-wal") && ignore.contains("backups/"));
        assert!(p.ensure_recommended_gitignore().unwrap().contains("已包含"));
        // Restic last-result persistence (no password anywhere).
        p.restic_record_result(true, "snapshot abc saved");
        let (ok, err) = p.restic_last();
        assert!(ok.unwrap().1.contains("snapshot abc"));
        assert!(err.is_none());
        // Verify-restore checksum comparison.
        let restored = root.join("restored");
        std::fs::create_dir_all(restored.join("Manuscript/Chinese")).unwrap();
        for sc in p.all_scenes() {
            let rel = format!("Manuscript/Chinese/{}.md", sc.id);
            std::fs::copy(p.dir.join(&rel), restored.join(&rel)).unwrap();
        }
        let report = verify_restore_tree(
            &p.dir.join("Manuscript/Chinese"), &restored.join("Manuscript/Chinese"));
        assert_eq!(report.checked, report.matched);
        std::fs::write(restored.join("Manuscript/Chinese")
            .join(format!("{}.md", p.all_scenes()[0].id)), "被篡改").unwrap();
        let report = verify_restore_tree(
            &p.dir.join("Manuscript/Chinese"), &restored.join("Manuscript/Chinese"));
        assert_eq!(report.mismatched.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn onboarding_persistence_and_help() {
        let root = temp_root("sup-onboarding");
        let mut state = onboarding_load(&root);
        assert!(!state.done && state.step == 0);
        state.writing_type = "双语小说".into();
        state.step = 2;
        state.tour.insert("open-board".into(), true);
        onboarding_save(&root, &state).unwrap();
        let loaded = onboarding_load(&root);
        assert_eq!(loaded.writing_type, "双语小说");
        assert_eq!(loaded.step, 2);
        assert_eq!(loaded.tour.get("open-board"), Some(&true));
        assert_eq!(tour_tasks().len(), 8);
        for module in ["dashboard", "manuscript", "characters", "world",
                       "plot", "timeline", "knowledge", "ai", "workbench",
                       "settings"] {
            let (title, body) = module_help(module);
            assert!(!title.is_empty() && body.len() > 10);
        }
        let (cause, next) = error_help("项目以只读模式打开");
        assert!(cause.contains("项目锁") && !next.is_empty());
        let diag = diagnostic_text("1.0.0", &root, None, "restic 未安装");
        assert!(diag.contains("可能原因") && diag.contains("下一步"));
        assert!(changelog_latest().contains("v4.3.0"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn read_only_guard_covers_new_write_paths() {
        let (root, p) = sample_project("sup-readonly");
        let dir = p.dir.clone();
        let scene_id = p.all_scenes()[0].id.clone();
        let chapter_id = p.chapters()[0].id.clone();
        drop(p);
        let mut ro = Project::open_read_only(&dir).unwrap();
        assert!(ro.add_research_note("x", "y").is_err());
        assert!(ro.save_beat(&mut Beat { title: "x".into(), ..Default::default() }).is_err());
        assert!(ro.apply_story_template("three-act", true).is_err());
        assert!(ro.apply_move_scenes(&[scene_id.clone()], &chapter_id, 0).is_err());
        assert!(ro.create_milestone("book", "", "x", "", "").is_err());
        assert!(ro.ensure_recommended_gitignore().is_err());
        assert!(ro.export_graph_svg("", 1, "", "circular").is_err());
        assert!(ro.set_research_compile_include("res-x", true).is_err());
        let report = ro.batch_snapshot(&[scene_id], "zh", "x", &mut |_, _, _| {});
        assert_eq!(report.failed.len(), 1, "只读批量快照逐项失败并报告");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn old_project_migrates_without_losing_manuscript() {
        // Simulate a pre-v0.9.2 project: create, then drop the new
        // tables/columns' data by hand is hard; instead build a
        // minimal old-schema DB + manuscript and open it.
        let root = temp_root("sup-migrate");
        let dir = root.join("Projects/old-book");
        std::fs::create_dir_all(dir.join("Manuscript/Chinese")).unwrap();
        std::fs::create_dir_all(dir.join("Manuscript/English")).unwrap();
        let meta = serde_json::json!({
            "id": "proj-old", "name": "旧书", "description": "",
            "language": "中文", "status": "Drafting", "target_words": 0,
            "created_at": 1, "updated_at": 1,
        });
        std::fs::write(dir.join("project.json"), meta.to_string()).unwrap();
        let body = "旧稿正文，逐字节保留。\n\n第二段 @research/旧资料";
        std::fs::write(dir.join("Manuscript/Chinese/sc-old.md"), body).unwrap();
        {
            let conn = rusqlite::Connection::open(dir.join("project.db")).unwrap();
            conn.execute_batch(
                "CREATE TABLE chapters(id TEXT PRIMARY KEY, title TEXT NOT NULL,\
                 sort INTEGER NOT NULL, status TEXT NOT NULL DEFAULT 'Draft',\
                 updated_at INTEGER NOT NULL);
                 CREATE TABLE scenes(id TEXT PRIMARY KEY, chapter_id TEXT NOT NULL,\
                 title TEXT NOT NULL, sort INTEGER NOT NULL,\
                 status TEXT NOT NULL DEFAULT 'Draft', pov TEXT NOT NULL DEFAULT '',\
                 location TEXT NOT NULL DEFAULT '', conflict TEXT NOT NULL DEFAULT '',\
                 updated_at INTEGER NOT NULL);
                 INSERT INTO chapters VALUES('ch-old','旧章',1,'Draft',1);
                 INSERT INTO scenes VALUES('sc-old','ch-old','旧场景',1,'Draft','','','',1);",
            ).unwrap();
        }
        let mut p = Project::open(&dir).unwrap();
        assert!(p.migration_backup.is_some(), "迁移前必须有 VACUUM INTO 备份");
        assert_eq!(p.read_scene_body("sc-old", "zh"), body);
        assert_eq!(std::fs::read_to_string(
            dir.join("Manuscript/Chinese/sc-old.md")).unwrap(), body);
        // New features work on the migrated project.
        p.add_research_note("旧资料", "内容").unwrap();
        assert!(p.unresolved_research_refs().is_empty());
        let (beats, _) = p.apply_story_template("qicheng", false).unwrap();
        assert!(beats > 0);
        drop(p);
        // Reopen: no second migration backup needed, data intact.
        let p2 = Project::open(&dir).unwrap();
        assert_eq!(p2.read_scene_body("sc-old", "zh"), body);
        assert_eq!(p2.research_items().len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
