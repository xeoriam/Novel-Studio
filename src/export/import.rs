//! DOCX / ODT reverse import (v0.7.0).
//!
//! Parses `word/document.xml` (DOCX) or `content.xml` (ODT) from the
//! zip package (stored + deflate, so files written by Word /
//! LibreOffice work, not just our own exports), extracts the title,
//! heading hierarchy (Heading 1/2, 标题 1/2, outline levels) and
//! paragraphs, and hands a structured book to the storage layer,
//! which imports it as new chapters of the current project or as a
//! brand-new project. TOC entries, captions, headers/footers and
//! page-number fields are skipped; a leading 第X章 prefix on chapter
//! headings is stripped so re-export does not duplicate numbering.
//!
//! XML parsing is a small hand-written tokenizer (elements,
//! attributes, entities, CDATA, comments) — enough for document.xml
//! / content.xml without pulling in a full XML crate.

use super::zip::read_zip;
use anyhow::{Context, Result};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportedScene {
    pub title: String,
    pub paras: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportedChapter {
    pub title: String,
    pub scenes: Vec<ImportedScene>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportedAnnotation {
    pub chapter_title: String,
    pub quote: String,
    pub note: String,
    pub author: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportedImage {
    pub name: String,
    pub alt: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportedBook {
    pub title: Option<String>,
    /// Paragraphs before the first chapter heading (cover
    /// description / preface).
    pub preface: Vec<String>,
    pub chapters: Vec<ImportedChapter>,
    /// v0.9.0 R-21: footnotes (label, text), comments converted to
    /// Novel Studio annotations, and embedded images.
    pub footnotes: Vec<(String, String)>,
    pub annotations: Vec<ImportedAnnotation>,
    pub images: Vec<ImportedImage>,
    pub warnings: Vec<String>,
}

impl ImportedBook {
    pub fn scene_count(&self) -> usize {
        self.chapters.iter().map(|c| c.scenes.len()).sum()
    }
    pub fn char_count(&self) -> usize {
        self.preface.iter().map(|p| p.chars().count()).sum::<usize>()
            + self.chapters.iter().flat_map(|c| &c.scenes)
                .flat_map(|s| &s.paras).map(|p| p.chars().count()).sum::<usize>()
    }
    /// Import preview line (R-21): chapters/scenes/chars before writing.
    pub fn preview_summary(&self) -> String {
        format!("将导入《{}》：{} 章 / {} 场景 / {} 字，脚注 {} 条，批注 {} 条，图片 {} 张{}",
            self.title.as_deref().unwrap_or("（无标题）"),
            self.chapters.len(), self.scene_count(), self.char_count(),
            self.footnotes.len(), self.annotations.len(), self.images.len(),
            if self.warnings.is_empty() { String::new() }
            else { format!("；提示：{}", self.warnings.join("；")) })
    }
}

// ------------------------------------------------------------ XML bits

#[derive(Debug, PartialEq)]
enum XmlEvent {
    Start { name: String, attrs: Vec<(String, String)>, self_closing: bool },
    End { name: String },
    Text(String),
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => {
                if let Some(hex) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
                    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                } else if let Some(dec) = entity.strip_prefix('#') {
                    dec.parse::<u32>().ok().and_then(char::from_u32)
                } else {
                    None
                }
            }
        };
        match decoded {
            Some(c) => out.push(c),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

fn tokenize_xml(xml: &str) -> Vec<XmlEvent> {
    let bytes = xml.as_bytes();
    let mut events = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'<' {
                i += 1;
            }
            let text = decode_entities(&xml[start..i]);
            if !text.is_empty() {
                events.push(XmlEvent::Text(text));
            }
            continue;
        }
        if xml[i..].starts_with("<!--") {
            i = xml[i..].find("-->").map(|p| i + p + 3).unwrap_or(bytes.len());
            continue;
        }
        if xml[i..].starts_with("<![CDATA[") {
            let start = i + 9;
            let end = xml[start..].find("]]>").map(|p| start + p).unwrap_or(bytes.len());
            events.push(XmlEvent::Text(xml[start..end].to_string()));
            i = (end + 3).min(bytes.len());
            continue;
        }
        if xml[i..].starts_with("<?") || xml[i..].starts_with("<!") {
            i = xml[i..].find('>').map(|p| i + p + 1).unwrap_or(bytes.len());
            continue;
        }
        // Find the closing '>' respecting quoted attribute values.
        let mut j = i + 1;
        let mut quote: Option<u8> = None;
        while j < bytes.len() {
            match (quote, bytes[j]) {
                (Some(q), b) if b == q => quote = None,
                (None, b'"') | (None, b'\'') => quote = Some(bytes[j]),
                (None, b'>') => break,
                _ => {}
            }
            j += 1;
        }
        let inside = &xml[i + 1..j.min(bytes.len())];
        i = (j + 1).min(bytes.len());
        if let Some(name) = inside.strip_prefix('/') {
            events.push(XmlEvent::End { name: name.trim().to_string() });
            continue;
        }
        let self_closing = inside.trim_end().ends_with('/');
        let inside = inside.trim_end().strip_suffix('/').unwrap_or(inside);
        // name + attributes
        let mut parts = inside.splitn(2, |c: char| c.is_whitespace());
        let name = parts.next().unwrap_or("").to_string();
        let attr_text = parts.next().unwrap_or("");
        let mut attrs: Vec<(String, String)> = Vec::new();
        let ab = attr_text.as_bytes();
        let mut k = 0usize;
        while k < ab.len() {
            while k < ab.len() && ab[k].is_ascii_whitespace() {
                k += 1;
            }
            if k >= ab.len() {
                break;
            }
            let name_start = k;
            while k < ab.len() && ab[k] != b'=' && !ab[k].is_ascii_whitespace() {
                k += 1;
            }
            let attr_name = &attr_text[name_start..k];
            while k < ab.len() && (ab[k].is_ascii_whitespace() || ab[k] == b'=') {
                k += 1;
            }
            if k < ab.len() && (ab[k] == b'"' || ab[k] == b'\'') {
                let q = ab[k];
                k += 1;
                let val_start = k;
                while k < ab.len() && ab[k] != q {
                    k += 1;
                }
                attrs.push((
                    attr_name.to_string(),
                    decode_entities(&attr_text[val_start..k]),
                ));
                k = (k + 1).min(ab.len());
            } else {
                attrs.push((attr_name.to_string(), String::new()));
            }
        }
        events.push(XmlEvent::Start { name, attrs, self_closing });
        if self_closing {
            if let XmlEvent::Start { name, .. } = events.last().unwrap() {
                let name = name.clone();
                events.push(XmlEvent::End { name });
            }
        }
    }
    events
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

// ------------------------------------------------------- classification

#[derive(Clone, Copy, PartialEq, Debug)]
enum ParaKind {
    Title,
    Heading1,
    Heading2,
    Body,
    Quote,
    Skip, // TOC entries, captions
}

fn classify_style(style: &str) -> ParaKind {
    let norm: String = style
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .collect::<String>()
        .to_lowercase();
    if norm.starts_with("toc") || norm.starts_with("目录") || norm == "caption" || norm == "题注" {
        return ParaKind::Skip;
    }
    if norm == "title" || norm == "标题" {
        return ParaKind::Title;
    }
    if norm == "heading1" || norm == "标题1" || norm == "heading1break" {
        return ParaKind::Heading1;
    }
    if norm == "heading2" || norm == "标题2" {
        return ParaKind::Heading2;
    }
    if norm.contains("quote") || norm.contains("引用") || norm == "题记" {
        return ParaKind::Quote;
    }
    ParaKind::Body
}

/// Strip a leading 第X章/节/回 numbering prefix from a chapter title
/// so export -> import -> export does not stack prefixes.
pub fn strip_chapter_prefix(title: &str) -> String {
    let t = title.trim();
    if let Some(rest) = t.strip_prefix('第') {
        // 第 + (digits | Chinese numerals) + 章/节/回 + optional separators
        let mut chars = rest.char_indices();
        let mut end = None;
        for (i, c) in &mut chars {
            if c == '章' || c == '节' || c == '回' {
                end = Some(i + c.len_utf8());
                break;
            }
            if !(c.is_ascii_digit() || "零一二三四五六七八九十百千万两".contains(c)) {
                break;
            }
        }
        if let Some(end) = end {
            let stripped = rest[end..].trim_start_matches([' ', '　', ':', '：', '-', '—', '、']);
            if !stripped.is_empty() {
                return stripped.to_string();
            }
        }
    }
    t.to_string()
}

struct BookBuilder {
    book: ImportedBook,
}

impl BookBuilder {
    fn new() -> Self {
        Self { book: ImportedBook::default() }
    }
    fn push(&mut self, kind: ParaKind, text: &str) {
        let text = text.trim();
        if text.is_empty() || kind == ParaKind::Skip {
            return;
        }
        match kind {
            ParaKind::Title => {
                if self.book.title.is_none() && self.book.chapters.is_empty() {
                    self.book.title = Some(text.to_string());
                } else {
                    self.push(ParaKind::Body, text);
                }
            }
            ParaKind::Heading1 => {
                if text == "目录" {
                    return; // TOC heading without a TOC style
                }
                self.book.chapters.push(ImportedChapter {
                    title: strip_chapter_prefix(text),
                    scenes: vec![ImportedScene {
                        title: "场景 1".into(),
                        paras: Vec::new(),
                    }],
                });
            }
            ParaKind::Heading2 => {
                if self.book.chapters.is_empty() {
                    self.push(ParaKind::Heading1, text);
                    return;
                }
                let ch = self.book.chapters.last_mut().unwrap();
                // Reuse the empty default scene for the first Heading2.
                if ch.scenes.len() == 1 && ch.scenes[0].paras.is_empty() {
                    ch.scenes[0].title = text.to_string();
                } else {
                    ch.scenes.push(ImportedScene { title: text.to_string(), paras: Vec::new() });
                }
            }
            ParaKind::Quote => self.push(ParaKind::Body, &format!("> {text}")),
            ParaKind::Body => {
                if self.book.chapters.is_empty() {
                    self.book.preface.push(text.to_string());
                } else {
                    let ch = self.book.chapters.last_mut().unwrap();
                    if ch.scenes.is_empty() {
                        ch.scenes.push(ImportedScene { title: "场景 1".into(), paras: Vec::new() });
                    }
                    ch.scenes.last_mut().unwrap().paras.push(text.to_string());
                }
            }
            ParaKind::Skip => {}
        }
    }
    fn finish(mut self, fallback_title: &str) -> ImportedBook {
        // Drop chapters with no text at all (e.g. a stray heading).
        self.book.chapters.retain(|c| {
            c.scenes.iter().any(|s| !s.paras.is_empty()) || !c.title.is_empty()
        });
        if self.book.chapters.is_empty() && !self.book.preface.is_empty() {
            // No headings at all: the whole document is one chapter.
            let paras = std::mem::take(&mut self.book.preface);
            self.book.chapters.push(ImportedChapter {
                title: fallback_title.to_string(),
                scenes: vec![ImportedScene { title: "场景 1".into(), paras }],
            });
        }
        self.book
    }
}

// ---------------------------------------------------------------- DOCX

pub fn parse_docx(bytes: &[u8], fallback_title: &str) -> Result<ImportedBook> {
    let entries = read_zip(bytes).context("不是有效的 DOCX 文件（zip 读取失败）")?;
    let document = entries
        .iter()
        .find(|(n, _)| n == "word/document.xml")
        .context("DOCX 缺少 word/document.xml")?;
    let document = String::from_utf8_lossy(&document.1).into_owned();

    // styleId -> style name, so localized style names （标题 1) classify.
    let mut style_names: std::collections::HashMap<String, String> = Default::default();
    if let Some((_, styles)) = entries.iter().find(|(n, _)| n == "word/styles.xml") {
        let styles = String::from_utf8_lossy(styles);
        let mut cur_id: Option<String> = None;
        for ev in tokenize_xml(&styles) {
            match ev {
                XmlEvent::Start { ref name, ref attrs, .. } if name == "w:style" => {
                    cur_id = attr(attrs, "w:styleId").map(|s| s.to_string());
                }
                XmlEvent::Start { ref name, ref attrs, .. } if name == "w:name" => {
                    if let (Some(id), Some(val)) = (&cur_id, attr(attrs, "w:val")) {
                        style_names.insert(id.clone(), val.to_string());
                    }
                }
                XmlEvent::End { ref name } if name == "w:style" => cur_id = None,
                _ => {}
            }
        }
    }

    // relationship id -> target (images), for DOCX image import
    let mut rel_targets: std::collections::HashMap<String, String> = Default::default();
    if let Some((_, rels)) = entries.iter().find(|(n, _)| n == "word/_rels/document.xml.rels") {
        for ev in tokenize_xml(&String::from_utf8_lossy(rels)) {
            if let XmlEvent::Start { ref name, ref attrs, .. } = ev {
                if name == "Relationship" {
                    if let (Some(id), Some(target)) = (attr(attrs, "Id"), attr(attrs, "Target")) {
                        rel_targets.insert(id.to_string(), target.to_string());
                    }
                }
            }
        }
    }
    let mut imported_images: Vec<ImportedImage> = Vec::new();
    let mut last_alt = String::new();
    let mut table_depth = 0usize;
    let mut row_cells: Vec<String> = Vec::new();
    let mut cell_text = String::new();

    let mut builder = BookBuilder::new();
    let mut in_para = false;
    let mut para_style = String::new();
    let mut outline_lvl: Option<u32> = None;
    let mut text = String::new();
    let mut in_text = false;
    for ev in tokenize_xml(&document) {
        match ev {
            XmlEvent::Start { ref name, ref attrs, .. } => match name.as_str() {
                "w:p" => {
                    in_para = true;
                    para_style.clear();
                    outline_lvl = None;
                    text.clear();
                }
                "w:pStyle" if in_para => {
                    para_style = attr(attrs, "w:val").unwrap_or("").to_string();
                }
                "w:outlineLvl" if in_para => {
                    outline_lvl = attr(attrs, "w:val").and_then(|v| v.parse().ok());
                }
                "w:t" => in_text = true,
                "w:tab" if in_para => text.push(' '),
                "w:br" if in_para => text.push('\n'),
                "w:tbl" => table_depth += 1,
                "wp:docPr" => {
                    last_alt = attr(attrs, "descr")
                        .or_else(|| attr(attrs, "title"))
                        .unwrap_or("").to_string();
                }
                "a:blip" => {
                    if let Some(rid) = attr(attrs, "r:embed") {
                        if let Some(target) = rel_targets.get(rid) {
                            let part = format!("word/{}", target.trim_start_matches('/'));
                            if let Some((_, data)) = entries.iter().find(|(n, _)| *n == part) {
                                let name = part.rsplit('/').next().unwrap_or("image.png").to_string();
                                imported_images.push(ImportedImage {
                                    name: name.clone(), alt: last_alt.clone(),
                                    bytes: data.clone(),
                                });
                                text.push_str(&format!("![{}](Assets/{name})", last_alt));
                            }
                        }
                    }
                }
                _ => {}
            },
            XmlEvent::End { ref name } => match name.as_str() {
                "w:t" => in_text = false,
                "w:tc" if table_depth > 0 => {
                    row_cells.push(cell_text.trim().to_string());
                    cell_text.clear();
                }
                "w:tr" if table_depth > 0 => {
                    if row_cells.iter().any(|c| !c.is_empty()) {
                        builder.push(ParaKind::Body, &row_cells.join(" | "));
                    }
                    row_cells.clear();
                }
                "w:tbl" => table_depth = table_depth.saturating_sub(1),
                "w:p" if in_para && table_depth > 0 => {
                    in_para = false;
                    if !cell_text.is_empty() && !text.trim().is_empty() {
                        cell_text.push(' ');
                    }
                    cell_text.push_str(text.trim());
                }
                "w:p" if in_para => {
                    in_para = false;
                    let style_name = style_names.get(&para_style).cloned().unwrap_or_else(|| para_style.clone());
                    let mut kind = classify_style(&style_name);
                    if kind == ParaKind::Body {
                        kind = classify_style(&para_style);
                    }
                    if kind == ParaKind::Body {
                        kind = match outline_lvl {
                            Some(0) => ParaKind::Heading1,
                            Some(1) => ParaKind::Heading2,
                            _ => ParaKind::Body,
                        };
                    }
                    builder.push(kind, &text);
                }
                _ => {}
            },
            XmlEvent::Text(t) => {
                if in_para && in_text {
                    text.push_str(&t);
                }
            }
        }
    }
    let mut book = builder.finish(fallback_title);
    book.images = imported_images;
    // Footnotes part -> footnotes list (+ appended definitions so
    // nothing is lost even before the footnote editor lands).
    if let Some((_, data)) = entries.iter().find(|(n, _)| n == "word/footnotes.xml") {
        let xml = String::from_utf8_lossy(data).into_owned();
        let mut cur_id = String::new();
        let mut cur_text = String::new();
        let mut in_t = false;
        for ev in tokenize_xml(&xml) {
            match ev {
                XmlEvent::Start { ref name, ref attrs, .. } if name == "w:footnote" => {
                    cur_id = attr(attrs, "w:id").unwrap_or("").to_string();
                    cur_text.clear();
                }
                XmlEvent::Start { ref name, .. } if name == "w:t" => in_t = true,
                XmlEvent::End { ref name } if name == "w:t" => in_t = false,
                XmlEvent::End { ref name } if name == "w:footnote" => {
                    let t = cur_text.trim().to_string();
                    if !t.is_empty() {
                        book.footnotes.push((cur_id.clone(), t));
                    }
                }
                XmlEvent::Text(t) if in_t => cur_text.push_str(&t),
                _ => {}
            }
        }
    }
    // Comments part -> Novel Studio annotations (chapter = last).
    if let Some((_, data)) = entries.iter().find(|(n, _)| n == "word/comments.xml") {
        let xml = String::from_utf8_lossy(data).into_owned();
        let mut author = String::new();
        let mut cur_text = String::new();
        let mut in_t = false;
        for ev in tokenize_xml(&xml) {
            match ev {
                XmlEvent::Start { ref name, ref attrs, .. } if name == "w:comment" => {
                    author = attr(attrs, "w:author").unwrap_or("").to_string();
                    cur_text.clear();
                }
                XmlEvent::Start { ref name, .. } if name == "w:t" => in_t = true,
                XmlEvent::End { ref name } if name == "w:t" => in_t = false,
                XmlEvent::End { ref name } if name == "w:comment" => {
                    let t = cur_text.trim().to_string();
                    if !t.is_empty() {
                        book.annotations.push(ImportedAnnotation {
                            chapter_title: book.chapters.last()
                                .map(|c| c.title.clone()).unwrap_or_default(),
                            quote: String::new(), note: t, author: author.clone(),
                        });
                    }
                }
                XmlEvent::Text(t) if in_t => cur_text.push_str(&t),
                _ => {}
            }
        }
    }
    Ok(book)
}

// ----------------------------------------------------------------- ODT

pub fn parse_odt(bytes: &[u8], fallback_title: &str) -> Result<ImportedBook> {
    let entries = read_zip(bytes).context("不是有效的 ODT 文件（zip 读取失败）")?;
    let content = entries
        .iter()
        .find(|(n, _)| n == "content.xml")
        .context("ODT 缺少 content.xml")?;
    let content = String::from_utf8_lossy(&content.1).into_owned();

    let mut builder = BookBuilder::new();
    // Stack of open paragraph-like elements: (tag, kind, text).
    let mut stack: Vec<(String, ParaKind, String)> = Vec::new();
    let mut skip_depth = 0usize; // inside office:annotation etc.
    for ev in tokenize_xml(&content) {
        match ev {
            XmlEvent::Start { ref name, ref attrs, .. } => {
                if name == "office:annotation" {
                    skip_depth += 1;
                    continue;
                }
                if skip_depth > 0 {
                    continue;
                }
                match name.as_str() {
                    "text:h" => {
                        let style = attr(attrs, "text:style-name").unwrap_or("");
                        let level: u32 = attr(attrs, "text:outline-level")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1);
                        let mut kind = classify_style(style);
                        if kind == ParaKind::Body {
                            kind = if level <= 1 { ParaKind::Heading1 } else { ParaKind::Heading2 };
                        }
                        stack.push((name.clone(), kind, String::new()));
                    }
                    "text:p" => {
                        let style = attr(attrs, "text:style-name").unwrap_or("");
                        let kind = classify_style(style);
                        stack.push((name.clone(), kind, String::new()));
                    }
                    "text:s" => {
                        if let Some((_, _, text)) = stack.last_mut() {
                            let count: usize = attr(attrs, "text:c")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(1);
                            text.push_str(&" ".repeat(count));
                        }
                    }
                    "text:tab" => {
                        if let Some((_, _, text)) = stack.last_mut() {
                            text.push(' ');
                        }
                    }
                    "draw:image" => {
                        if let Some(href) = attr(attrs, "xlink:href") {
                            if let Some((_, data)) = entries.iter().find(|(n, _)| n == href) {
                                let name = href.rsplit('/').next().unwrap_or("image.png").to_string();
                                builder.book.images.push(ImportedImage {
                                    name: name.clone(), alt: String::new(),
                                    bytes: data.clone(),
                                });
                                if let Some((_, _, text)) = stack.last_mut() {
                                    text.push_str(&format!("![](Assets/{name})"));
                                }
                            }
                        }
                    }
                    "text:line-break" => {
                        if let Some((_, _, text)) = stack.last_mut() {
                            text.push('\n');
                        }
                    }
                    _ => {}
                }
            }
            XmlEvent::End { ref name } => {
                if name == "office:annotation" {
                    skip_depth = skip_depth.saturating_sub(1);
                    continue;
                }
                if (name == "text:h" || name == "text:p")
                    && stack.last().map(|(tag, _, _)| tag == name).unwrap_or(false)
                {
                    let (_, kind, text) = stack.pop().unwrap();
                    builder.push(kind, &text);
                }
            }
            XmlEvent::Text(t) => {
                if skip_depth == 0 {
                    if let Some((_, _, text)) = stack.last_mut() {
                        text.push_str(&t);
                    }
                }
            }
        }
    }
    Ok(builder.finish(fallback_title))
}

/// Parse a .docx / .odt file by extension.
pub fn parse_document_file(path: &Path) -> Result<ImportedBook> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let fallback = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "导入章节".into());
    let bytes = std::fs::read(path)
        .with_context(|| format!("无法读取导入文件: {}", path.display()))?;
    match ext.as_str() {
        "docx" => parse_docx(&bytes, &fallback),
        "odt" => parse_odt(&bytes, &fallback),
        "epub" => super::formats::parse_epub(&bytes, &fallback),
        "html" | "htm" | "xhtml" => {
            super::formats::parse_html(&String::from_utf8_lossy(&bytes), &fallback)
        }
        "fountain" => {
            super::formats::parse_fountain(&String::from_utf8_lossy(&bytes), &fallback)
        }
        "rtf" => super::formats::parse_rtf(&String::from_utf8_lossy(&bytes), &fallback),
        "md" | "markdown" | "txt" => Ok(
            super::formats::parse_markdown_ext(
                &String::from_utf8_lossy(&bytes), &fallback).book),
        _ => anyhow::bail!(
            "不支持的导入格式 .{ext}（支持 .docx/.odt/.epub/.html/.fountain/.rtf/.md）"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::document::{build_docx_book, build_odt_book};
    use crate::export::model::*;

    fn sample_doc() -> BookDoc {
        BookDoc {
            title: "雾港来信".into(),
            description: "一封迟到了十年的信 & 一个秘密。".into(),
            cover_image: None,
            chapters: vec![
                BookChapter {
                    title: "第1章 雾港".into(),
                    blocks: vec![
                        Block::Para("雾从海面上漫过来。".into()),
                        Block::Para("灯塔的光一明一灭，<像>谁在眨眼睛。".into()),
                    ],
                },
                BookChapter {
                    title: "第2章 灯塔".into(),
                    blocks: vec![Block::Para("老陈说，雾里有人喊他的名字。".into())],
                },
            ],
            ..Default::default()
        }
    }

    fn assert_roundtrip(book: &ImportedBook) {
        assert_eq!(book.title.as_deref(), Some("雾港来信"));
        assert_eq!(book.chapters.len(), 2, "{book:?}");
        // 第X章 prefix stripped on import.
        assert_eq!(book.chapters[0].title, "雾港");
        assert_eq!(book.chapters[1].title, "灯塔");
        assert_eq!(
            book.chapters[0].scenes[0].paras,
            vec!["雾从海面上漫过来。", "灯塔的光一明一灭，<像>谁在眨眼睛。"]
        );
        assert_eq!(book.chapters[1].scenes[0].paras, vec!["老陈说，雾里有人喊他的名字。"]);
    }

    #[test]
    fn docx_odt_roundtrip_minimal_and_submission() {
        let doc = sample_doc();
        for opts in [
            ExportTemplate::Minimal.default_options(),
            ExportTemplate::Submission.default_options(),
        ] {
            // Submission adds cover + TOC: TOC entries must be skipped,
            // cover description lands in preface, chapters stay exact.
            let docx = build_docx_book(&doc, &opts);
            assert_roundtrip(&parse_docx(&docx, "x").unwrap());
            let odt = build_odt_book(&doc, &opts);
            assert_roundtrip(&parse_odt(&odt, "x").unwrap());
        }
        let book = parse_docx(
            &build_docx_book(&doc, &ExportTemplate::Submission.default_options()),
            "x",
        )
        .unwrap();
        assert_eq!(book.preface, vec!["一封迟到了十年的信 & 一个秘密。"]);
    }

    #[test]
    fn import_heading2_scenes_and_no_heading_fallback() {
        // Hand-built DOCX-ish document.xml with Heading2 scene splits
        // and a localized style name.
        let document = "<?xml version=\"1.0\"?><w:document xmlns:w=\"urn:x\"><w:body>\
            <w:p><w:pPr><w:pStyle w:val=\"Title\"/></w:pPr><w:r><w:t>书名</w:t></w:r></w:p>\
            <w:p><w:pPr><w:pStyle w:val=\"H1\"/></w:pPr><w:r><w:t>第一章 开端</w:t></w:r></w:p>\
            <w:p><w:pPr><w:pStyle w:val=\"Heading2\"/></w:pPr><w:r><w:t>场景甲</w:t></w:r></w:p>\
            <w:p><w:r><w:t>正文甲。</w:t></w:r></w:p>\
            <w:p><w:pPr><w:pStyle w:val=\"Heading2\"/></w:pPr><w:r><w:t>场景乙</w:t></w:r></w:p>\
            <w:p><w:r><w:t>正文乙。</w:t></w:r></w:p>\
            </w:body></w:document>";
        let styles = "<?xml version=\"1.0\"?><w:styles xmlns:w=\"urn:x\">\
            <w:style w:styleId=\"H1\"><w:name w:val=\"标题 1\"/></w:style></w:styles>";
        let bytes = crate::export::zip::zip_write(&[
            crate::export::zip::ZipEntry { name: "word/document.xml", data: document.as_bytes(), compress: true },
            crate::export::zip::ZipEntry { name: "word/styles.xml", data: styles.as_bytes(), compress: true },
        ]);
        let book = parse_docx(&bytes, "x").unwrap();
        assert_eq!(book.title.as_deref(), Some("书名"));
        assert_eq!(book.chapters.len(), 1);
        assert_eq!(book.chapters[0].title, "开端");
        assert_eq!(book.chapters[0].scenes.len(), 2);
        assert_eq!(book.chapters[0].scenes[0].title, "场景甲");
        assert_eq!(book.chapters[0].scenes[1].paras, vec!["正文乙。"]);

        // No headings at all -> one chapter named by fallback.
        let odt = crate::export::zip::zip_write(&[crate::export::zip::ZipEntry {
            name: "content.xml",
            data: "<office:document-content xmlns:office=\"urn:o\" xmlns:text=\"urn:t\">\
                   <office:body><office:text>\
                   <text:p>只有正文一段。</text:p><text:p>第二段。</text:p>\
                   </office:text></office:body></office:document-content>"
                .as_bytes(),
            compress: true,
        }]);
        let book = parse_odt(&odt, "无题").unwrap();
        assert_eq!(book.chapters.len(), 1);
        assert_eq!(book.chapters[0].title, "无题");
        assert_eq!(book.chapters[0].scenes[0].paras.len(), 2);

        assert_eq!(strip_chapter_prefix("第十二章 归途"), "归途");
        assert_eq!(strip_chapter_prefix("楔子"), "楔子");
        assert_eq!(strip_chapter_prefix("第3节"), "第3节");
    }

    /// Import files produced by LibreOffice (real-world deflate +
    /// style naming) when present in /tmp/ns-export-check/lo2.
    /// Ignored: generate samples + convert with LibreOffice first.
    #[test]
    #[ignore]
    fn import_libreoffice_files_if_present() {
        let dir = std::path::Path::new("/tmp/ns-export-check/lo2");
        let mut checked = 0;
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext != "docx" && ext != "odt" {
                continue;
            }
            let book = parse_document_file(&path).unwrap();
            println!("{}: title={:?} chapters={:?}", path.display(), book.title,
                book.chapters.iter().map(|c| &c.title).collect::<Vec<_>>());
            assert_eq!(book.chapters.len(), 3, "{}", path.display());
            assert!(book.chapters[0].scenes[0].paras.iter().any(|t| t.contains("雾从海面上漫过来")));
            checked += 1;
        }
        assert!(checked >= 1, "no LibreOffice files found in {}", dir.display());
    }
}
