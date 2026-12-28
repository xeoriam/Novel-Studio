//! Export model (v0.7.0): template presets, options, the format-neutral
//! book document the DOCX/ODT/PDF builders consume, and the pre-export
//! structure preview shown in the export panel.

use std::path::PathBuf;

/// Export template preset. Each preset fixes page geometry and type
/// metrics; the cover/TOC/header-footer/chapter-break toggles in
/// [`ExportOptions`] start from the preset defaults and can then be
/// flipped individually in the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportTemplate {
    /// 投稿版: A4, 12pt/1.5, wide margins — what editors ask for.
    Submission,
    /// 打印版: A4, 10.5pt/1.7, book-like margins, denser pages.
    Print,
    /// 简洁版: no cover/TOC/header-footer, chapters run on.
    Minimal,
}

impl ExportTemplate {
    pub fn from_id(id: &str) -> Self {
        match id {
            "print" => Self::Print,
            "minimal" => Self::Minimal,
            _ => Self::Submission,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Submission => "submission",
            Self::Print => "print",
            Self::Minimal => "minimal",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Submission => "投稿版",
            Self::Print => "打印版",
            Self::Minimal => "简洁版",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Submission => {
                "A4 · 正文 12pt/1.5 倍行距 · 首行缩进两字 · 宽边距，含封面、目录、页眉页脚、章前分页，适合投稿/送审"
            }
            Self::Print => {
                "A4 · 正文 10.5pt/1.7 倍行距 · 首行缩进两字 · 书籍式边距，含封面、目录、页眉页脚、章前分页，适合打印装订"
            }
            Self::Minimal => {
                "A4 · 正文 11pt/1.5 倍行距 · 段间空行不缩进 · 窄边距，无封面/目录/页眉页脚，章节连排，适合快速通读"
            }
        }
    }
    pub fn metrics(self) -> TemplateMetrics {
        // A4 = 595.28 x 841.89 pt.
        match self {
            Self::Submission => TemplateMetrics {
                page_w: 595.28, page_h: 841.89,
                margin_top: 72.0, margin_bottom: 72.0,
                margin_left: 90.0, margin_right: 90.0,
                body_pt: 12.0, line_spacing: 1.5, first_line_indent_em: 2.0,
                para_space_after_pt: 0.0, title_pt: 26.0, heading_pt: 16.0,
            },
            Self::Print => TemplateMetrics {
                page_w: 595.28, page_h: 841.89,
                margin_top: 64.0, margin_bottom: 64.0,
                margin_left: 68.0, margin_right: 68.0,
                body_pt: 10.5, line_spacing: 1.7, first_line_indent_em: 2.0,
                para_space_after_pt: 0.0, title_pt: 24.0, heading_pt: 15.0,
            },
            Self::Minimal => TemplateMetrics {
                page_w: 595.28, page_h: 841.89,
                margin_top: 56.0, margin_bottom: 56.0,
                margin_left: 56.0, margin_right: 56.0,
                body_pt: 11.0, line_spacing: 1.5, first_line_indent_em: 0.0,
                para_space_after_pt: 6.0, title_pt: 20.0, heading_pt: 15.0,
            },
        }
    }
    pub fn default_options(self) -> ExportOptions {
        let mut o = ExportOptions { template: self, ..ExportOptions::base() };
        match self {
            Self::Submission | Self::Print => {
                o.cover = true; o.toc = true;
                o.header_footer = true; o.chapter_page_break = true;
            }
            Self::Minimal => {
                o.cover = false; o.toc = false;
                o.header_footer = false; o.chapter_page_break = false;
            }
        }
        o
    }
}

/// Page/type geometry for one template, in PostScript points. All
/// three builders (DOCX twips, ODT cm, PDF pt) derive from this so
/// the formats stay as consistent as their models allow.
#[derive(Clone, Copy, Debug)]
pub struct TemplateMetrics {
    pub page_w: f32,
    pub page_h: f32,
    pub margin_top: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    pub margin_right: f32,
    pub body_pt: f32,
    pub line_spacing: f32,
    pub first_line_indent_em: f32,
    pub para_space_after_pt: f32,
    pub title_pt: f32,
    pub heading_pt: f32,
}

impl TemplateMetrics {
    pub fn text_width(&self) -> f32 {
        self.page_w - self.margin_left - self.margin_right
    }
    pub fn text_height(&self) -> f32 {
        self.page_h - self.margin_top - self.margin_bottom
    }
    pub fn line_height(&self) -> f32 {
        self.body_pt * self.line_spacing
    }
    /// Rough CJK characters per full page (full-width glyphs).
    pub fn chars_per_page(&self) -> usize {
        let per_line = (self.text_width() / self.body_pt).floor().max(1.0);
        let lines = (self.text_height() / self.line_height()).floor().max(1.0);
        (per_line * lines) as usize
    }
}

/// Export options (v0.9.0 Compile): the v0.7.0 template + toggles
/// plus the Compile-preset surface (metadata / placeholders /
/// layout overrides). String fields keep it Clone (not Copy).
#[derive(Clone, Debug, PartialEq)]
pub struct ExportOptions {
    pub template: ExportTemplate,
    pub cover: bool,
    pub toc: bool,
    pub header_footer: bool,
    pub chapter_page_break: bool,
    // metadata (R-20); anonymous strips author everywhere
    pub author: String,
    pub anonymous: bool,
    pub language: String,
    pub keywords: String,
    pub copyright: String,
    pub version_label: String,
    // placeholder templates for header/footer/cover (R-19)
    pub header_template: String,
    pub footer_template: String,
    pub cover_template: String, // classic / minimal / title-only
    pub odd_even_header: bool,
    pub toc_depth: u8, // 1 chapters, 2 + scene headings
    pub scene_separator: String,
    pub scene_page_break: bool,
    pub show_scene_titles: bool,
    pub footnote_mode: String, // footnote / endnote / none
    pub include_annotations: bool,
    pub image_mode: String, // embed / scale / omit / compress (v2 re-encode)
    pub image_scale: f32,
    // style overrides (0 / empty = inherit template)
    pub font_family: String,
    pub latin_font_family: String,
    pub body_pt: f32,
    pub heading_pt: f32,
    pub line_spacing: f32,
    pub title_style: String, // left / center
    pub chapter_title_template: String,
    /// v0.9.1 R-14: final / show / accept
    pub revision_mode: String,
    /// v0.9.1 R-30: all / exclude / only (AI-marked segments)
    pub ai_content_mode: String,
}

impl ExportOptions {
    pub fn base() -> Self {
        Self {
            template: ExportTemplate::Submission,
            cover: true, toc: true, header_footer: true, chapter_page_break: true,
            author: String::new(), anonymous: false, language: "zh-CN".into(),
            keywords: String::new(), copyright: String::new(), version_label: String::new(),
            header_template: "{project_title}".into(),
            footer_template: "{page}".into(),
            cover_template: "classic".into(), odd_even_header: false,
            toc_depth: 1, scene_separator: String::new(), scene_page_break: false,
            show_scene_titles: false, footnote_mode: "footnote".into(),
            include_annotations: false, image_mode: "embed".into(), image_scale: 1.0,
            font_family: "Noto Serif SC".into(), latin_font_family: "Georgia".into(),
            body_pt: 0.0, heading_pt: 0.0, line_spacing: 0.0,
            title_style: "center".into(),
            chapter_title_template: "第{chapter_number}章 {chapter_title}".into(),
            revision_mode: "final".into(),
            ai_content_mode: "all".into(),
        }
    }
    /// Effective metrics: template geometry with Compile overrides.
    pub fn metrics(&self) -> TemplateMetrics {
        let mut m = self.template.metrics();
        if self.body_pt > 0.0 { m.body_pt = self.body_pt.clamp(6.0, 36.0); }
        if self.heading_pt > 0.0 { m.heading_pt = self.heading_pt.clamp(8.0, 48.0); }
        if self.line_spacing > 0.0 { m.line_spacing = self.line_spacing.clamp(1.0, 3.0); }
        m
    }
    pub fn effective_author(&self) -> &str {
        if self.anonymous { "" } else { self.author.trim() }
    }
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportTemplate::Submission.default_options()
    }
}

/// An image referenced from the manuscript (`![alt](path)`) or used as
/// the cover (`Assets/cover.*`). Bytes are loaded once when the book
/// document is assembled; builders embed them natively.
#[derive(Clone, Debug)]
pub struct BookImage {
    pub name: String,       // file name, for package entry naming
    pub ext: String,        // png / jpg / jpeg / gif (lowercase)
    pub alt: String,
    pub bytes: Vec<u8>,
    pub width_px: u32,
    pub height_px: u32,
}

#[derive(Clone, Debug)]
pub enum Block {
    Para(String),
    Image(BookImage),
    /// Scene heading (Compile show_scene_titles / Heading 2).
    SceneHeading(String),
    Quote(String),
    Separator(String),
    Table(Vec<Vec<String>>),
    /// Footnote/endnote definition (R-20 data layer; editing UI is
    /// v0.9.0 lower half). Rendered per ExportOptions::footnote_mode.
    Footnote { label: String, text: String },
}

impl Block {
    pub fn text_len(&self) -> usize {
        match self {
            Block::Para(t) | Block::SceneHeading(t) | Block::Quote(t) | Block::Separator(t) => t.chars().count(),
            Block::Image(_) => 0,
            Block::Table(rows) => rows.iter().flatten().map(|c| c.chars().count()).sum(),
            Block::Footnote { text, .. } => text.chars().count(),
        }
    }
    pub fn plain_text(&self) -> String {
        match self {
            Block::Para(t) | Block::SceneHeading(t) | Block::Quote(t) | Block::Separator(t) => t.clone(),
            Block::Image(img) => img.alt.clone(),
            Block::Table(rows) => rows.iter().map(|r| r.join(" | ")).collect::<Vec<_>>().join("\n"),
            Block::Footnote { label, text } => format!("[^{label}]: {text}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct BookChapter {
    pub title: String, // full heading text, e.g. "第1章 雾港"
    pub blocks: Vec<Block>,
}

/// Format-neutral whole-book document.
#[derive(Clone, Debug, Default)]
pub struct BookDoc {
    pub title: String,
    pub description: String,
    pub cover_image: Option<BookImage>,
    pub chapters: Vec<BookChapter>,
    // v0.9.0 metadata (R-20)
    pub author: String,
    pub language: String,
    pub keywords: String,
    pub copyright: String,
    pub version_label: String,
}

impl BookDoc {
    pub fn total_chars(&self) -> usize {
        self.chapters
            .iter()
            .flat_map(|c| c.blocks.iter())
            .map(|b| b.text_len())
            .sum()
    }
    pub fn paragraph_count(&self) -> usize {
        self.chapters
            .iter()
            .flat_map(|c| c.blocks.iter())
            .filter(|b| matches!(b, Block::Para(_)))
            .count()
    }
    pub fn image_count(&self) -> usize {
        self.chapters
            .iter()
            .flat_map(|c| c.blocks.iter())
            .filter(|b| matches!(b, Block::Image(_)))
            .count()
            + usize::from(self.cover_image.is_some())
    }
    /// Every distinct character that will be typeset (cover, TOC,
    /// headers/footers, page numbers, body) — the PDF font subset is
    /// built from exactly this set.
    pub fn used_chars(&self, opts: &ExportOptions) -> std::collections::BTreeSet<char> {
        let mut set = std::collections::BTreeSet::new();
        let add = |s: &str, set: &mut std::collections::BTreeSet<char>| {
            set.extend(s.chars());
        };
        add(&self.title, &mut set);
        add(&self.description, &mut set);
        add(&self.author, &mut set);
        add(&opts.header_template, &mut set);
        add(&opts.footer_template, &mut set);
        add(&opts.scene_separator, &mut set);
        add("注释脚注尾注", &mut set);
        if opts.toc {
            add("目录", &mut set);
        }
        // Page numbers + header separator are always potentially used.
        add("0123456789·—- /", &mut set);
        if let Some(cover) = &self.cover_image {
            add(&cover.alt, &mut set);
        }
        for ch in &self.chapters {
            add(&ch.title, &mut set);
            for block in &ch.blocks {
                add(&block.plain_text(), &mut set);
            }
        }
        set
    }
}

/// Structure preview shown before exporting (export panel).
#[derive(Clone, Debug)]
pub struct ExportPreview {
    pub title: String,
    pub chapter_count: usize,
    pub scene_count: usize,
    pub total_words: usize,
    pub paragraph_count: usize,
    pub image_count: usize,
    pub estimated_pages: usize,
    pub template_label: String,
    pub template_description: String,
    /// (chapter heading, words) in order.
    pub chapters: Vec<(String, usize)>,
}

/// Estimate page count for a book under the given options: body pages
/// from characters-per-page, plus cover, TOC pages (one line per
/// chapter), and the waste from chapter page breaks (half a page per
/// chapter on average). Deliberately labelled an estimate in the UI;
/// the PDF builder reports the exact count after export.
pub fn estimate_pages(doc: &BookDoc, opts: &ExportOptions) -> usize {
    let m = opts.metrics();
    let cpp = m.chars_per_page().max(1) as f64;
    let mut pages = doc.total_chars() as f64 / cpp;
    if opts.chapter_page_break && doc.chapters.len() > 1 {
        pages += (doc.chapters.len() - 1) as f64 * 0.5;
    }
    let mut total = pages.ceil() as usize;
    if opts.cover {
        total += 1;
    }
    if opts.toc {
        let lines_per_page = (m.text_height() / (m.body_pt * 1.9)).floor().max(1.0) as usize;
        total += doc.chapters.len().div_ceil(lines_per_page).max(1);
    }
    total.max(1)
}

/// Load an image file if it exists and is a supported raster type.
/// Returns None (caller keeps the markdown text) for anything else.
pub fn load_image(path: &PathBuf, alt: &str) -> Option<BookImage> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif") {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let (width_px, height_px) = image_dimensions(&ext, &bytes)?;
    Some(BookImage {
        name: path.file_name()?.to_string_lossy().into_owned(),
        ext,
        alt: alt.to_string(),
        bytes,
        width_px,
        height_px,
    })
}

/// Pixel dimensions from PNG IHDR / JPEG SOF / GIF header — enough to
/// size the image in DOCX (EMU), ODT (cm) and PDF (pt) without a
/// full image decoder.
pub fn image_dimensions(ext: &str, bytes: &[u8]) -> Option<(u32, u32)> {
    match ext {
        "png" => {
            if bytes.len() < 24 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
                return None;
            }
            let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
            let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
            Some((w, h))
        }
        "gif" => {
            if bytes.len() < 10 || !bytes.starts_with(b"GIF") {
                return None;
            }
            let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
            let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
            Some((w, h))
        }
        "jpg" | "jpeg" => {
            // Walk JPEG markers to a Start-Of-Frame segment.
            let mut i = 2usize;
            while i + 9 <= bytes.len() {
                if bytes[i] != 0xFF {
                    return None;
                }
                let marker = bytes[i + 1];
                let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
                if (0xC0..=0xCF).contains(&marker) && marker != 0xC4 && marker != 0xC8 && marker != 0xCC {
                    let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                    let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                    return Some((w, h));
                }
                i += 2 + len;
            }
            None
        }
        _ => None,
    }
}

/// Display size (pt) for an image inside the text column: fit width,
/// never upscale beyond 96dpi natural size, cap height at 60% of the
/// text height so one picture cannot swallow a page.
pub fn image_display_pt(img: &BookImage, m: &TemplateMetrics) -> (f32, f32) {
    let natural_w = img.width_px as f32 * 72.0 / 96.0;
    let natural_h = img.height_px as f32 * 72.0 / 96.0;
    let max_w = m.text_width();
    let max_h = m.text_height() * 0.6;
    let scale = (max_w / natural_w).min(max_h / natural_h).min(1.0);
    ((natural_w * scale).max(1.0), (natural_h * scale).max(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_doc() -> BookDoc {
        BookDoc {
            title: "雾港来信".into(),
            description: "简介".into(),
            cover_image: None,
            chapters: vec![
                BookChapter {
                    title: "第1章 雾港".into(),
                    blocks: vec![Block::Para("雾。".repeat(600))],
                },
                BookChapter {
                    title: "第2章 灯塔".into(),
                    blocks: vec![Block::Para("光。".repeat(600))],
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn templates_defaults_and_page_estimate() {
        let sub = ExportTemplate::Submission.default_options();
        assert!(sub.cover && sub.toc && sub.header_footer && sub.chapter_page_break);
        let min = ExportTemplate::Minimal.default_options();
        assert!(!min.cover && !min.toc && !min.header_footer && !min.chapter_page_break);
        assert_eq!(ExportTemplate::from_id("print"), ExportTemplate::Print);
        assert_eq!(ExportTemplate::from_id("bogus"), ExportTemplate::Submission);

        let doc = sample_doc();
        let sub_pages = estimate_pages(&doc, &sub);
        let min_pages = estimate_pages(&doc, &min);
        // Cover + TOC + chapter break must cost pages vs minimal.
        assert!(sub_pages >= min_pages + 2, "{sub_pages} vs {min_pages}");
        assert!(min_pages >= 2);
        // Denser print template fits more chars per page than submission.
        assert!(
            ExportTemplate::Print.metrics().chars_per_page()
                > ExportTemplate::Submission.metrics().chars_per_page()
        );
        let used = doc.used_chars(&sub);
        assert!(used.contains(&'雾') && used.contains(&'目') && used.contains(&'5'));
    }

    #[test]
    fn image_dimension_parsing() {
        // Minimal PNG header (IHDR width/height at bytes 16..24).
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&[0, 0, 0, 13]);
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&800u32.to_be_bytes());
        png.extend_from_slice(&600u32.to_be_bytes());
        assert_eq!(image_dimensions("png", &png), Some((800, 600)));
        let gif = b"GIF89a\x40\x01\xc8\x00".to_vec();
        assert_eq!(image_dimensions("gif", &gif), Some((320, 200)));
        // JPEG: SOI, APP0, SOF0 with h=480 w=640.
        let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        jpg.extend_from_slice(&[0u8; 14]);
        jpg.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]);
        jpg.extend_from_slice(&480u16.to_be_bytes());
        jpg.extend_from_slice(&640u16.to_be_bytes());
        assert_eq!(image_dimensions("jpg", &jpg), Some((640, 480)));
        assert_eq!(image_dimensions("png", b"not a png"), None);
    }
}
